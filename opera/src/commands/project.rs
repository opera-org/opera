use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::git;
use crate::socket::SocketResponse;
use crate::state::{AppState, BranchState, BranchStatus, ProjectState, ProjectStatus};
use crate::tmux;

pub async fn handle_init(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("project:init — register project in config and state")
}

pub async fn handle_remove(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("project:remove — tear down tmux socket, clean up state")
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

    // Check if tmux socket already exists for this project
    let (status, sessions) = if tmux::socket_exists(&project_name) {
        // Already running — just update state
        let sessions = tmux::list_sessions(&project_name).unwrap_or_default();
        update_project_state(&mut app, &project_name, root_dir, &sessions);
        if let Err(e) = app.persist() {
            return SocketResponse::error(format!("Failed to persist state: {e}"));
        }
        ("already_running", sessions)
    } else {
        // Discover existing git worktrees
        let worktrees = match git::list_worktrees(root_dir) {
            Ok(wt) => wt,
            Err(e) => {
                return SocketResponse::error(format!("Failed to list worktrees: {e}"));
            }
        };

        // Create the main/default branch session first (this starts the tmux server)
        if let Err(e) = tmux::create_branch_session(&project_name, default_branch, root_dir, windows) {
            return SocketResponse::error(format!("Failed to create main session: {e}"));
        }

        let mut sessions_created = vec![default_branch.clone()];

        // Create sessions for any other worktree branches
        for wt in &worktrees {
            if wt.branch == *default_branch {
                continue;
            }
            let dir = wt.path.to_string_lossy();
            if let Err(e) = tmux::create_branch_session(&project_name, &wt.branch, &dir, windows) {
                eprintln!("Warning: failed to create session for branch '{}': {e}", wt.branch);
                continue;
            }
            sessions_created.push(wt.branch.clone());
        }

        // Update state
        update_project_state(&mut app, &project_name, root_dir, &sessions_created);
        if let Err(e) = app.persist() {
            return SocketResponse::error(format!("Failed to persist state: {e}"));
        }
        ("started", sessions_created)
    };

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "status": status,
        "sessions": sessions,
        "attach": format!("tmux -L opera-{project_name} attach"),
    }))
}

fn update_project_state(
    app: &mut AppState,
    project_name: &str,
    root_dir: &str,
    sessions: &[String],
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

    for session in sessions {
        project
            .branches
            .entry(session.clone())
            .or_insert_with(|| BranchState {
                name: session.clone(),
                worktree_path: None,
                tmux_session: Some(session.clone()),
                tasks: HashMap::new(),
                status: BranchStatus::Active,
            });
    }
}
