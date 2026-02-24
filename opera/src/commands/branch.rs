use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::git;
use crate::socket::SocketResponse;
use crate::state::{self, AppState, BranchState, BranchStatus};
use crate::tmux;

pub async fn handle_create(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };
    let branch = match payload.get("branch").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'branch' in payload"),
    };

    if !crate::validate::is_valid_slug(&branch) {
        return SocketResponse::error(format!(
            "Invalid branch name '{branch}': must be a lowercase slug (a-z, 0-9, hyphens, must start/end with alphanumeric)"
        ));
    }

    let mut app = app_state.lock().await;

    // Validate project in config
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in config"
            ))
        }
    };

    // Validate project tmux socket is running
    if !tmux::socket_exists(&project_name) {
        return SocketResponse::error(format!(
            "Project '{project_name}' is not started. Run `opera {project_name} start` first."
        ));
    }

    // Check branch doesn't already exist in state
    if let Some(project_state) = app.state.projects.get(&project_name) {
        if project_state.branches.contains_key(&branch) {
            return SocketResponse::error(format!(
                "Branch '{branch}' already exists in project '{project_name}'"
            ));
        }
    }

    let root_dir = &project_config.root;

    // Compute worktree path: <root.parent()>/<project>-<branch>/
    let root_path = std::path::Path::new(root_dir);
    let parent = match root_path.parent() {
        Some(p) => p,
        None => return SocketResponse::error("Cannot determine parent directory of project root"),
    };
    let worktree_path = parent.join(format!("{}-{}", project_name, branch.replace('/', "-")));
    let worktree_str = worktree_path.to_string_lossy().to_string();

    // Create git worktree
    if let Err(e) = git::create_worktree(root_dir, &branch, &worktree_str) {
        return SocketResponse::error(format!("Failed to create worktree: {e}"));
    }

    // Copy env files (non-fatal)
    if !project_config.env_files.is_empty() {
        if let Err(e) = git::copy_env_files(root_dir, &worktree_str, &project_config.env_files) {
            eprintln!("Warning: failed to copy env files: {e}");
        }
    }

    // Create tmux session for the branch
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = tmux::create_branch_session(
        &project_name,
        &session,
        &worktree_str,
        &project_config.windows,
    ) {
        return SocketResponse::error(format!("Failed to create tmux session: {e}"));
    }

    // Update state
    let project_state = app
        .state
        .projects
        .entry(project_name.clone())
        .or_insert_with(|| crate::state::ProjectState {
            name: project_name.clone(),
            root_dir: root_dir.into(),
            tmux_socket: Some(format!("opera-{project_name}")),
            branches: HashMap::new(),
            status: crate::state::ProjectStatus::Active,
        });

    project_state.branches.insert(
        branch.clone(),
        BranchState {
            name: branch.clone(),
            worktree_path: Some(worktree_path.clone()),
            tmux_session: Some(session),
            tasks: HashMap::new(),
            status: BranchStatus::Active,
        },
    );

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    let config = app.config.clone();
    drop(app);

    // Notify bot (best-effort). Bot looks up chatId from its own store.
    state::notify_bot(&config, "branch:created", &serde_json::json!({
        "projectName": project_name,
        "branchName": branch,
    })).await;

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "worktreePath": worktree_str,
        "attach": format!("tmux -L opera-{project_name} attach -t {project_name}/{branch}"),
    }))
}

pub async fn handle_start(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };
    let branch = match payload.get("branch").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'branch' in payload"),
    };

    let app = app_state.lock().await;

    // Validate project in state
    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in state. Start it first."
            ))
        }
    };

    // Validate branch in project
    if !project_state.branches.contains_key(&branch) {
        return SocketResponse::error(format!(
            "Branch '{branch}' not found in project '{project_name}'"
        ));
    }

    // Verify tmux session exists
    let session = tmux::session_name(&project_name, &branch);
    if !tmux::session_exists(&project_name, &session) {
        return SocketResponse::error(format!(
            "Tmux session '{session}' not found for project '{project_name}'"
        ));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "attach": format!("tmux -L opera-{project_name} attach -t {session}"),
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
    let branch = match payload.get("branch").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'branch' in payload"),
    };
    let force = payload
        .get("force")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut app = app_state.lock().await;

    // Validate project in config
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in config"
            ))
        }
    };

    // Validate project in state
    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in state"
            ))
        }
    };

    // Validate branch exists
    if !project_state.branches.contains_key(&branch) {
        return SocketResponse::error(format!(
            "Branch '{branch}' not found in project '{project_name}'"
        ));
    }

    // Prevent removing the default branch
    if branch == project_config.default_branch {
        return SocketResponse::error(format!(
            "Cannot remove default branch '{branch}'. Use `opera {project_name} remove` to tear down the entire project."
        ));
    }

    // Get worktree path from state
    let worktree_path = project_state.branches[&branch]
        .worktree_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string());

    // If not force, check if worktree is dirty
    if !force {
        if let Some(ref wt_path) = worktree_path {
            match git::is_worktree_dirty(wt_path) {
                Ok(true) => {
                    return SocketResponse::error(format!(
                        "Branch '{branch}' has uncommitted changes. Use force to remove anyway."
                    ));
                }
                Ok(false) => {}
                Err(e) => {
                    return SocketResponse::error(format!(
                        "Failed to check worktree status: {e}"
                    ));
                }
            }
        }
    }

    // Kill tmux session (best-effort)
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = tmux::kill_session(&project_name, &session) {
        eprintln!("Warning: failed to kill tmux session '{session}': {e}");
    }

    // Remove git worktree
    let root_dir = &project_config.root;
    if let Some(ref wt_path) = worktree_path {
        if let Err(e) = git::remove_worktree(root_dir, wt_path, force) {
            return SocketResponse::error(format!("Failed to remove worktree: {e}"));
        }
    }

    // Delete git branch ref (non-fatal — branch may already be gone)
    if let Err(e) = git::delete_branch(root_dir, &branch, force) {
        eprintln!("Warning: failed to delete git branch '{branch}': {e}");
    }

    // Remove branch from state
    if let Some(project_state) = app.state.projects.get_mut(&project_name) {
        project_state.branches.remove(&branch);
    }

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    let config = app.config.clone();
    drop(app);

    // Notify bot (best-effort). Bot looks up chatId from its own store.
    state::notify_bot(&config, "branch:removed", &serde_json::json!({
        "projectName": project_name,
        "branchName": branch,
    })).await;

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "status": "removed",
    }))
}

pub async fn handle_prune(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };
    let force = payload
        .get("force")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut app = app_state.lock().await;

    // Validate project in config
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in config"
            ))
        }
    };

    let root_dir = &project_config.root;
    let default_branch = &project_config.default_branch;

    // Get merged branches from git
    let merged = match git::list_merged_branches(root_dir, default_branch) {
        Ok(branches) => branches,
        Err(e) => {
            return SocketResponse::error(format!("Failed to list merged branches: {e}"))
        }
    };

    if merged.is_empty() {
        return SocketResponse::success(serde_json::json!({
            "project": project_name,
            "pruned": [],
            "errors": [],
        }));
    }

    // Only prune branches that are tracked in state
    let tracked_branches: Vec<String> = match app.state.projects.get(&project_name) {
        Some(ps) => ps
            .branches
            .keys()
            .filter(|b| merged.contains(b) && *b != default_branch)
            .cloned()
            .collect(),
        None => Vec::new(),
    };

    if tracked_branches.is_empty() {
        // Still delete git branch refs for merged branches not in state
        let mut pruned = Vec::new();
        let mut errors = Vec::new();
        for branch in &merged {
            if branch == default_branch {
                continue;
            }
            match git::delete_branch(root_dir, branch, force) {
                Ok(()) => pruned.push(branch.clone()),
                Err(e) => errors.push(format!("{branch}: {e}")),
            }
        }
        return SocketResponse::success(serde_json::json!({
            "project": project_name,
            "pruned": pruned,
            "errors": errors,
        }));
    }

    // If not force, check for dirty worktrees
    if !force {
        for branch in &tracked_branches {
            if let Some(ps) = app.state.projects.get(&project_name) {
                if let Some(bs) = ps.branches.get(branch) {
                    if let Some(ref wt_path) = bs.worktree_path {
                        let wt_str = wt_path.to_string_lossy().to_string();
                        match git::is_worktree_dirty(&wt_str) {
                            Ok(true) => {
                                return SocketResponse::error(format!(
                                    "Branch '{branch}' has uncommitted changes. Use --force to prune anyway."
                                ));
                            }
                            Ok(false) => {}
                            Err(_) => {} // worktree may not exist on disk
                        }
                    }
                }
            }
        }
    }

    let mut pruned = Vec::new();
    let mut errors = Vec::new();

    // Clean up tracked branches (tmux + worktree + git branch + state)
    for branch in &tracked_branches {
        // Kill tmux session (best-effort)
        let session = tmux::session_name(&project_name, branch);
        let _ = tmux::kill_session(&project_name, &session);

        // Remove worktree (best-effort)
        if let Some(ps) = app.state.projects.get(&project_name) {
            if let Some(bs) = ps.branches.get(branch) {
                if let Some(ref wt_path) = bs.worktree_path {
                    let wt_str = wt_path.to_string_lossy().to_string();
                    let _ = git::remove_worktree(root_dir, &wt_str, force);
                }
            }
        }

        // Delete git branch ref
        if let Err(e) = git::delete_branch(root_dir, branch, force) {
            errors.push(format!("{branch}: {e}"));
        }

        // Remove from state
        if let Some(ps) = app.state.projects.get_mut(&project_name) {
            ps.branches.remove(branch);
        }

        pruned.push(branch.clone());
    }

    // Also delete git refs for merged branches not tracked in state
    for branch in &merged {
        if branch == default_branch || tracked_branches.contains(branch) {
            continue;
        }
        match git::delete_branch(root_dir, branch, force) {
            Ok(()) => pruned.push(branch.clone()),
            Err(e) => errors.push(format!("{branch}: {e}")),
        }
    }

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    let config = app.config.clone();
    drop(app);

    // Notify bot for each pruned branch
    for branch in &pruned {
        state::notify_bot(&config, "branch:removed", &serde_json::json!({
            "projectName": project_name,
            "branchName": branch,
        })).await;
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "pruned": pruned,
        "errors": errors,
    }))
}

pub async fn handle_list(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let project_name = match payload.get("project").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'project' in payload"),
    };

    let app = app_state.lock().await;

    // Validate project in state
    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in state. Start it first."
            ))
        }
    };

    let branches: Vec<serde_json::Value> = project_state
        .branches
        .values()
        .map(|b| {
            serde_json::json!({
                "name": b.name,
                "status": format!("{:?}", b.status).to_lowercase(),
                "worktreePath": b.worktree_path.as_ref().map(|p| p.to_string_lossy().to_string()),
                "tmuxSession": b.tmux_session,
            })
        })
        .collect();

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branches": branches,
    }))
}
