use std::sync::Arc;
use tokio::sync::Mutex;

use crate::claude;
use crate::socket::SocketResponse;
use crate::state::{AppState, ClaudeMode, TaskState};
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
    let task = match payload.get("task").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'task' in payload"),
    };

    if !crate::validate::is_valid_slug(&task) {
        return SocketResponse::error(format!(
            "Invalid task name '{task}': must be a lowercase slug (a-z, 0-9, hyphens, must start/end with alphanumeric)"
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

    // Validate branch exists in state
    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => {
            return SocketResponse::error(format!(
                "Project '{project_name}' not found in state. Start it first."
            ))
        }
    };

    let branch_state = match project_state.branches.get(&branch) {
        Some(bs) => bs,
        None => {
            return SocketResponse::error(format!(
                "Branch '{branch}' not found in project '{project_name}'"
            ))
        }
    };

    // Check task doesn't already exist
    if branch_state.tasks.contains_key(&task) {
        return SocketResponse::error(format!(
            "Task '{task}' already exists in branch '{branch}'"
        ));
    }

    // Get the worktree path from the branch state (or project root for default branch)
    let dir = branch_state
        .worktree_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| project_config.root.clone());

    // Create tmux window
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = tmux::create_task_window(&project_name, &session, &task, &dir) {
        return SocketResponse::error(format!("Failed to create tmux window: {e}"));
    }

    // Update state
    let project_state = app.state.projects.get_mut(&project_name).unwrap();
    let branch_state = project_state.branches.get_mut(&branch).unwrap();
    branch_state.tasks.insert(
        task.clone(),
        TaskState {
            name: task.clone(),
            tmux_window: Some(task.clone()),
            claude_session_id: None,
            mode: ClaudeMode::Interactive,
        },
    );

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "attach": format!("tmux -L opera-{project_name} attach -t {session}:{task}"),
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
    let task = match payload.get("task").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'task' in payload"),
    };

    let mut app = app_state.lock().await;

    // Validate project in config
    if !app.config.projects.contains_key(&project_name) {
        return SocketResponse::error(format!(
            "Project '{project_name}' not found in config"
        ));
    }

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
    let branch_state = match project_state.branches.get(&branch) {
        Some(bs) => bs,
        None => {
            return SocketResponse::error(format!(
                "Branch '{branch}' not found in project '{project_name}'"
            ))
        }
    };

    // Validate task exists
    if !branch_state.tasks.contains_key(&task) {
        return SocketResponse::error(format!(
            "Task '{task}' not found in branch '{branch}'"
        ));
    }

    // Kill tmux window (idempotent)
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = tmux::kill_window(&project_name, &session, &task) {
        eprintln!("Warning: failed to kill tmux window '{task}': {e}");
    }

    // Remove task from state
    let project_state = app.state.projects.get_mut(&project_name).unwrap();
    let branch_state = project_state.branches.get_mut(&branch).unwrap();
    branch_state.tasks.remove(&task);

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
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

    // Validate branch exists
    let branch_state = match project_state.branches.get(&branch) {
        Some(bs) => bs,
        None => {
            return SocketResponse::error(format!(
                "Branch '{branch}' not found in project '{project_name}'"
            ))
        }
    };

    let tasks: Vec<serde_json::Value> = branch_state
        .tasks
        .values()
        .map(|t| {
            serde_json::json!({
                "name": t.name,
                "tmuxWindow": t.tmux_window,
                "claudeSessionId": t.claude_session_id,
                "mode": format!("{:?}", t.mode).to_lowercase(),
            })
        })
        .collect();

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "tasks": tasks,
    }))
}

pub async fn handle_claude_spawn(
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
    let task = match payload.get("task").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'task' in payload"),
    };

    let mut app = app_state.lock().await;

    // Validate project, branch, task exist
    let project_config = match app.config.projects.get(&project_name) {
        Some(cfg) => cfg.clone(),
        None => return SocketResponse::error(format!("Project '{project_name}' not found in config")),
    };

    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => return SocketResponse::error(format!("Project '{project_name}' not found in state")),
    };

    let branch_state = match project_state.branches.get(&branch) {
        Some(bs) => bs,
        None => return SocketResponse::error(format!("Branch '{branch}' not found in project '{project_name}'")),
    };

    if !branch_state.tasks.contains_key(&task) {
        return SocketResponse::error(format!("Task '{task}' not found in branch '{branch}'"));
    }

    // Get worktree path
    let worktree_path = branch_state.worktree_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| project_config.root.clone());

    // Spawn claude
    let skip_permissions = project_config.claude_mode == crate::config::ClaudePermissions::Auto;
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = claude::spawn_claude(&project_name, &branch, &session, &task, &worktree_path, &task, skip_permissions) {
        return SocketResponse::error(format!("Failed to spawn Claude: {e}"));
    }

    // Update task state
    if let Some(ps) = app.state.projects.get_mut(&project_name) {
        if let Some(bs) = ps.branches.get_mut(&branch) {
            if let Some(ts) = bs.tasks.get_mut(&task) {
                ts.mode = if skip_permissions {
                    crate::state::ClaudeMode::Auto
                } else {
                    crate::state::ClaudeMode::Interactive
                };
            }
        }
    }

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    let attach = format!(
        "tmux -L opera-{} attach -t {}:{}", project_name, session, task
    );

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "status": "claude_spawned",
        "attach": attach,
    }))
}

pub async fn handle_claude_stop(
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
    let task = match payload.get("task").and_then(|v| v.as_str()) {
        Some(name) => name.to_string(),
        None => return SocketResponse::error("Missing 'task' in payload"),
    };

    let mut app = app_state.lock().await;

    // Validate project, branch, task exist
    let project_state = match app.state.projects.get(&project_name) {
        Some(ps) => ps,
        None => return SocketResponse::error(format!("Project '{project_name}' not found in state")),
    };

    let branch_state = match project_state.branches.get(&branch) {
        Some(bs) => bs,
        None => return SocketResponse::error(format!("Branch '{branch}' not found")),
    };

    if !branch_state.tasks.contains_key(&task) {
        return SocketResponse::error(format!("Task '{task}' not found in branch '{branch}'"));
    }

    // Stop claude
    let session = tmux::session_name(&project_name, &branch);
    if let Err(e) = claude::stop_claude(&project_name, &session, &task) {
        return SocketResponse::error(format!("Failed to stop Claude: {e}"));
    }

    // Update task state back to Interactive
    if let Some(ps) = app.state.projects.get_mut(&project_name) {
        if let Some(bs) = ps.branches.get_mut(&branch) {
            if let Some(ts) = bs.tasks.get_mut(&task) {
                ts.mode = crate::state::ClaudeMode::Interactive;
            }
        }
    }

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "status": "claude_stopped",
    }))
}
