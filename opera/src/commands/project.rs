use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::git;
use crate::socket::SocketResponse;
use crate::state::{AppState, BranchState, BranchStatus, ProjectState, ProjectStatus};
use crate::tmux;

pub async fn handle_init(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };
    let root = match payload.get("root").and_then(|v| v.as_str()) {
        Some(r) => r.to_string(),
        None => return SocketResponse::error("Missing 'root' in payload"),
    };

    // Validate project name (alphanumeric, hyphens, underscores)
    if project_name.is_empty()
        || !project_name.chars().next().unwrap().is_alphanumeric()
        || !project_name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return SocketResponse::error(format!(
            "Invalid project name '{project_name}': must start with alphanumeric and contain only alphanumeric, hyphens, underscores"
        ));
    }

    // Validate root directory exists
    let root_expanded = crate::config::expand_tilde(&root);
    if !std::path::Path::new(&root_expanded).exists() {
        return SocketResponse::error(format!("Root directory does not exist: {root}"));
    }

    let mut app = app_state.lock().await;

    // Check project doesn't already exist
    if app.config.projects.contains_key(&project_name) {
        return SocketResponse::error(format!("Project '{project_name}' already exists in config"));
    }

    // Optional fields
    let default_branch = payload.get("defaultBranch")
        .and_then(|v| v.as_str())
        .unwrap_or("main")
        .to_string();
    let windows: Vec<crate::config::WindowEntry> = payload.get("windows")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_else(|| vec![crate::config::WindowEntry::Simple("editor".to_string())]);
    let env_files: Vec<String> = payload.get("envFiles")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let claude_mode: crate::config::ClaudePermissions = payload.get("claudeMode")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    // Create project config
    let project_config = crate::config::ProjectConfig {
        root: root_expanded.clone(),
        default_branch: default_branch.clone(),
        windows,
        env_files,
        setup_command: None,
        claude_mode,
    };

    // Insert into config
    app.config.projects.insert(project_name.clone(), project_config);

    // Insert into state
    app.state.projects.insert(
        project_name.clone(),
        ProjectState {
            name: project_name.clone(),
            root_dir: root_expanded.clone().into(),
            tmux_socket: None,
            branches: HashMap::new(),
            status: ProjectStatus::Stopped,
        },
    );

    // Write config to disk
    if let Err(e) = crate::config::write_config(&app.config) {
        return SocketResponse::error(format!("Failed to write config: {e}"));
    }

    // Persist state
    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "root": root_expanded,
        "status": "initialized",
    }))
}

pub async fn handle_remove(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };

    let mut app = app_state.lock().await;

    // Validate project exists in config
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => return SocketResponse::error(format!("Project '{project_name}' not found in config")),
    };

    // Kill tmux server for this project (idempotent)
    if let Err(e) = tmux::kill_project(&project_name) {
        eprintln!("Warning: failed to kill tmux for project '{project_name}': {e}");
    }

    // Remove worktrees (except main/default branch)
    if let Some(project_state) = app.state.projects.get(&project_name) {
        for (branch_name, branch_state) in &project_state.branches {
            if *branch_name == project_config.default_branch {
                continue;
            }
            if let Some(ref wt_path) = branch_state.worktree_path {
                let wt_str = wt_path.to_string_lossy().to_string();
                if let Err(e) = git::remove_worktree(&project_config.root, &wt_str, true) {
                    eprintln!("Warning: failed to remove worktree for branch '{branch_name}': {e}");
                }
            }
        }
    }

    // Remove from config and state
    app.config.projects.remove(&project_name);
    app.state.projects.remove(&project_name);

    // Write config to disk
    if let Err(e) = crate::config::write_config(&app.config) {
        return SocketResponse::error(format!("Failed to write config: {e}"));
    }

    // Persist state
    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "status": "removed",
    }))
}

pub async fn handle_list(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let app = app_state.lock().await;

    let projects: Vec<serde_json::Value> = app.config.projects.iter().map(|(name, cfg)| {
        let state = app.state.projects.get(name);
        let status = state
            .map(|s| format!("{:?}", s.status).to_lowercase())
            .unwrap_or_else(|| "stopped".to_string());
        let branch_count = state.map(|s| s.branches.len()).unwrap_or(0);
        let tmux_running = state.map(|s| s.tmux_socket.is_some()).unwrap_or(false)
            && tmux::socket_exists(name);

        serde_json::json!({
            "name": name,
            "root": cfg.root,
            "defaultBranch": cfg.default_branch,
            "status": status,
            "branches": branch_count,
            "tmuxRunning": tmux_running,
        })
    }).collect();

    SocketResponse::success(serde_json::json!({ "projects": projects }))
}

pub async fn handle_start(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };

    let mut app = app_state.lock().await;

    // Look up project in config
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in config. Add it to opera.json first."
            ))
        }
    };

    let root_dir = &project_config.root;
    let default_branch = &project_config.default_branch;
    let windows = &project_config.windows;

    // Discover existing git worktrees (needed for both paths to populate state)
    let worktrees = git::list_worktrees(root_dir).unwrap_or_default();

    // Check if tmux socket already exists for this project
    let (status, branches) = if tmux::socket_exists(&project_name) {
        // Already running — just update state
        // list_sessions returns full session names (project/branch), extract branch names
        let sessions = tmux::list_sessions(&project_name).unwrap_or_default();
        let prefix = format!("{}/", project_name);
        let branch_names: Vec<String> = sessions
            .iter()
            .filter_map(|s| s.strip_prefix(&prefix).map(String::from))
            .collect();
        update_project_state(&mut app, &project_name, root_dir, &branch_names, &worktrees);
        if let Err(e) = app.persist() {
            return SocketResponse::error(format!("Failed to persist state: {e}"));
        }
        ("already_running", branch_names)
    } else {
        // Skip branches already merged into default
        let merged = git::list_merged_branches(root_dir, default_branch).unwrap_or_default();

        // Create the main/default branch session first (this starts the tmux server)
        let default_session = tmux::session_name(&project_name, default_branch);
        if let Err(e) = tmux::create_branch_session(&project_name, &default_session, root_dir, windows) {
            return SocketResponse::error(format!("Failed to create main session: {e}"));
        }

        let mut branches_created = vec![default_branch.clone()];

        // Create sessions for any other worktree branches
        for wt in &worktrees {
            if wt.branch == *default_branch {
                continue;
            }
            if merged.contains(&wt.branch) {
                eprintln!("Skipping merged branch '{}' (run prune to clean up)", wt.branch);
                continue;
            }
            let dir = wt.path.to_string_lossy();
            let session = tmux::session_name(&project_name, &wt.branch);
            if let Err(e) = tmux::create_branch_session(&project_name, &session, &dir, windows) {
                eprintln!("Warning: failed to create session for branch '{}': {e}", wt.branch);
                continue;
            }
            branches_created.push(wt.branch.clone());
        }

        // Update state
        update_project_state(&mut app, &project_name, root_dir, &branches_created, &worktrees);
        if let Err(e) = app.persist() {
            return SocketResponse::error(format!("Failed to persist state: {e}"));
        }
        ("started", branches_created)
    };

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "status": status,
        "sessions": branches,
        "attach": format!("tmux -L opera-{project_name} attach"),
    }))
}

fn update_project_state(
    app: &mut AppState,
    project_name: &str,
    root_dir: &str,
    sessions: &[String],
    worktrees: &[git::WorktreeInfo],
) {
    let project = app
        .state
        .projects
        .entry(project_name.to_string())
        .or_insert_with(|| ProjectState {
            name: project_name.to_string(),
            root_dir: root_dir.into(),
            tmux_socket: Some(format!("opera-{project_name}")),
            branches: HashMap::new(),
            status: ProjectStatus::Active,
        });

    project.status = ProjectStatus::Active;
    project.tmux_socket = Some(format!("opera-{project_name}"));

    // Remove branches that no longer have tmux sessions
    let session_set: std::collections::HashSet<&str> =
        sessions.iter().map(|s| s.as_str()).collect();
    project.branches.retain(|name, _| session_set.contains(name.as_str()));

    for branch in sessions {
        let session = tmux::session_name(project_name, branch);
        let wt_path = worktrees
            .iter()
            .find(|wt| wt.branch == *branch)
            .map(|wt| wt.path.clone());
        project
            .branches
            .entry(branch.clone())
            .or_insert_with(|| BranchState {
                name: branch.clone(),
                worktree_path: wt_path.clone(),
                tmux_session: Some(session.clone()),
                tasks: HashMap::new(),
                status: BranchStatus::Active,
            });
        // Always refresh worktree_path and tmux_session from reality
        if let Some(bs) = project.branches.get_mut(branch) {
            if bs.worktree_path.is_none() {
                bs.worktree_path = wt_path;
            }
            bs.tmux_session = Some(session);
        }
    }
}
