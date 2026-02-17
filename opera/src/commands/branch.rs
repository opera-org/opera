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
    let worktree_path = parent.join(format!("{}-{}", project_name, branch));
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
    if let Err(e) = tmux::create_branch_session(
        &project_name,
        &branch,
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
            tmux_session: Some(branch.clone()),
            tasks: HashMap::new(),
            status: BranchStatus::Active,
        },
    );

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    // Extract what we need for bot notification, then drop the lock
    let config = app.config.clone();
    let chat_id = project_config.chat_id;
    drop(app);

    if let Some(chat_id) = chat_id {
        state::notify_bot(&config, "branch:created", &serde_json::json!({
            "projectName": project_name,
            "branchName": branch,
            "chatId": chat_id,
        })).await;
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "worktreePath": worktree_str,
        "attach": format!("tmux -L opera-{project_name} attach -t {branch}"),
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
    if !tmux::session_exists(&project_name, &branch) {
        return SocketResponse::error(format!(
            "Tmux session '{branch}' not found for project '{project_name}'"
        ));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "attach": format!("tmux -L opera-{project_name} attach -t {branch}"),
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
    if let Err(e) = tmux::kill_session(&project_name, &branch) {
        eprintln!("Warning: failed to kill tmux session '{branch}': {e}");
    }

    // Remove git worktree
    let root_dir = &project_config.root;
    if let Some(ref wt_path) = worktree_path {
        if let Err(e) = git::remove_worktree(root_dir, wt_path, force) {
            return SocketResponse::error(format!("Failed to remove worktree: {e}"));
        }
    }

    // Remove branch from state
    if let Some(project_state) = app.state.projects.get_mut(&project_name) {
        project_state.branches.remove(&branch);
    }

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    // Extract what we need for bot notification, then drop the lock
    let config = app.config.clone();
    let chat_id = project_config.chat_id;
    drop(app);

    if let Some(chat_id) = chat_id {
        state::notify_bot(&config, "branch:removed", &serde_json::json!({
            "projectName": project_name,
            "branchName": branch,
            "chatId": chat_id,
        })).await;
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "status": "removed",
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
