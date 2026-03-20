use std::sync::Arc;
use tokio::sync::Mutex;

use crate::claude;
use crate::socket::SocketResponse;
use crate::state::{AppState, ClaudeMode, TaskState};
use crate::stream::StreamMeta;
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
            planner_session_id: None,
            executor_session_id: None,
            phase: None,
            output_path: None,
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

    // Stop any streaming watcher for this task
    app.streams.stop(&project_name, &branch, &task);

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "status": "claude_stopped",
    }))
}

/// Helper: validate project/branch/task and return (config, worktree_path, session).
fn validate_pipeline_payload(
    app: &AppState,
    payload: &serde_json::Value,
) -> Result<(String, String, String, String, String, bool), SocketResponse> {
    let project_name = payload
        .get("project").and_then(|v| v.as_str())
        .ok_or_else(|| SocketResponse::error("Missing 'project' in payload"))?
        .to_string();
    let branch = payload
        .get("branch").and_then(|v| v.as_str())
        .ok_or_else(|| SocketResponse::error("Missing 'branch' in payload"))?
        .to_string();
    let task = payload
        .get("task").and_then(|v| v.as_str())
        .ok_or_else(|| SocketResponse::error("Missing 'task' in payload"))?
        .to_string();

    let project_config = app.config.projects.get(&project_name)
        .ok_or_else(|| SocketResponse::error(format!("Project '{project_name}' not found in config")))?;

    let project_state = app.state.projects.get(&project_name)
        .ok_or_else(|| SocketResponse::error(format!("Project '{project_name}' not found in state")))?;

    let branch_state = project_state.branches.get(&branch)
        .ok_or_else(|| SocketResponse::error(format!("Branch '{branch}' not found in project '{project_name}'")))?;

    // For pipeline spawns, auto-create task if it doesn't exist yet
    // (the bot creates tasks in its own store; the server may not have them)

    let worktree_path = branch_state.worktree_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| project_config.root.clone());

    let skip_permissions = project_config.claude_mode == crate::config::ClaudePermissions::Auto;
    let session = tmux::session_name(&project_name, &branch);

    Ok((project_name, branch, task, worktree_path, session, skip_permissions))
}

/// Headless Claude spawn for the planning phase.
/// Expects: { project, branch, task, prompt, sessionId? }
pub async fn handle_claude_spawn_plan(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let mut app = app_state.lock().await;

    let (project_name, branch, task, worktree_path, session, _) =
        match validate_pipeline_payload(&app, payload) {
            Ok(v) => v,
            Err(resp) => return resp,
        };

    let prompt = match payload.get("prompt").and_then(|v| v.as_str()) {
        Some(p) => p.to_string(),
        None => return SocketResponse::error("Missing 'prompt' in payload"),
    };
    let resume_session_id = payload.get("sessionId").and_then(|v| v.as_str());

    // Auto-create task (tmux window) if it doesn't exist on the server
    {
        let project_state = app.state.projects.get(&project_name).unwrap();
        let branch_state = project_state.branches.get(&branch).unwrap();
        if !branch_state.tasks.contains_key(&task) {
            let dir = worktree_path.clone();
            if let Err(e) = tmux::create_task_window(&project_name, &session, &task, &dir) {
                return SocketResponse::error(format!("Failed to create tmux window: {e}"));
            }
            let project_state = app.state.projects.get_mut(&project_name).unwrap();
            let branch_state = project_state.branches.get_mut(&branch).unwrap();
            branch_state.tasks.insert(
                task.clone(),
                TaskState {
                    name: task.clone(),
                    tmux_window: Some(task.clone()),
                    claude_session_id: None,
                    mode: ClaudeMode::Interactive,
                    planner_session_id: None,
                    executor_session_id: None,
                    phase: None,
                    output_path: None,
                },
            );
        }
    }

    // Write prompt to file
    let opera_dir = std::path::Path::new(&worktree_path).join(".opera");
    if let Err(e) = std::fs::create_dir_all(&opera_dir) {
        return SocketResponse::error(format!("Failed to create .opera dir: {e}"));
    }

    let prompt_file = opera_dir.join(format!("{task}-prompt.md"));
    if let Err(e) = std::fs::write(&prompt_file, &prompt) {
        return SocketResponse::error(format!("Failed to write prompt file: {e}"));
    }

    let output_file = opera_dir.join(format!("{task}-plan.ndjson"));
    let prompt_file_str = prompt_file.to_string_lossy().to_string();
    let output_file_str = output_file.to_string_lossy().to_string();

    // Planning uses restricted tools — read-only
    let system_prompt = "You are in PLAN MODE. Analyze the codebase and propose a detailed implementation plan. Do NOT make any code changes. Only read files, explore the structure, and output a plan.";

    if let Err(e) = claude::spawn_claude_headless(
        &project_name,
        &branch,
        &session,
        &task,
        &worktree_path,
        &task,
        "plan",
        &prompt_file_str,
        &output_file_str,
        resume_session_id,
        false, // Plan phase: don't skip permissions
        Some("Read,Glob,Grep"), // Read-only tools for planning
        Some(system_prompt),
    ) {
        return SocketResponse::error(format!("Failed to spawn Claude (plan): {e}"));
    }

    // Update task state
    if let Some(ps) = app.state.projects.get_mut(&project_name) {
        if let Some(bs) = ps.branches.get_mut(&branch) {
            if let Some(ts) = bs.tasks.get_mut(&task) {
                ts.phase = Some("plan".to_string());
                ts.output_path = Some(output_file_str.clone());
            }
        }
    }

    // Start streaming watcher
    let config = app.config.clone();
    app.streams.start(
        StreamMeta {
            project: project_name.clone(),
            branch: branch.clone(),
            task: task.clone(),
        },
        output_file.clone(),
        config,
    );

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "status": "planning",
    }))
}

/// Headless Claude spawn for the execution phase.
/// Expects: { project, branch, task, sessionId, prompt? }
pub async fn handle_claude_spawn_execute(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let mut app = app_state.lock().await;

    let (project_name, branch, task, worktree_path, session, skip_permissions) =
        match validate_pipeline_payload(&app, payload) {
            Ok(v) => v,
            Err(resp) => return resp,
        };

    let session_id = match payload.get("sessionId").and_then(|v| v.as_str()) {
        Some(s) => s.to_string(),
        None => return SocketResponse::error("Missing 'sessionId' in payload"),
    };

    // Auto-create task (tmux window) if it doesn't exist on the server
    {
        let project_state = app.state.projects.get(&project_name).unwrap();
        let branch_state = project_state.branches.get(&branch).unwrap();
        if !branch_state.tasks.contains_key(&task) {
            let dir = worktree_path.clone();
            if let Err(e) = tmux::create_task_window(&project_name, &session, &task, &dir) {
                return SocketResponse::error(format!("Failed to create tmux window: {e}"));
            }
            let project_state = app.state.projects.get_mut(&project_name).unwrap();
            let branch_state = project_state.branches.get_mut(&branch).unwrap();
            branch_state.tasks.insert(
                task.clone(),
                TaskState {
                    name: task.clone(),
                    tmux_window: Some(task.clone()),
                    claude_session_id: None,
                    mode: ClaudeMode::Interactive,
                    planner_session_id: None,
                    executor_session_id: None,
                    phase: None,
                    output_path: None,
                },
            );
        }
    }

    // Write execution prompt to file
    let opera_dir = std::path::Path::new(&worktree_path).join(".opera");
    if let Err(e) = std::fs::create_dir_all(&opera_dir) {
        return SocketResponse::error(format!("Failed to create .opera dir: {e}"));
    }

    // Use custom prompt if provided (continuation mode), otherwise default
    let prompt = payload.get("prompt").and_then(|v| v.as_str())
        .unwrap_or("Execute the plan you proposed. Make all the code changes.");
    let prompt_file = opera_dir.join(format!("{task}-exec-prompt.md"));
    if let Err(e) = std::fs::write(&prompt_file, prompt) {
        return SocketResponse::error(format!("Failed to write prompt file: {e}"));
    }

    let output_file = opera_dir.join(format!("{task}-exec.ndjson"));
    let prompt_file_str = prompt_file.to_string_lossy().to_string();
    let output_file_str = output_file.to_string_lossy().to_string();

    if let Err(e) = claude::spawn_claude_headless(
        &project_name,
        &branch,
        &session,
        &task,
        &worktree_path,
        &task,
        "execute",
        &prompt_file_str,
        &output_file_str,
        Some(&session_id),
        true, // Execution from TG always skips permissions — user approved via TG keyboard
        None, // No tool restrictions for execution
        None, // No system prompt override for execution
    ) {
        return SocketResponse::error(format!("Failed to spawn Claude (execute): {e}"));
    }

    // Update task state
    if let Some(ps) = app.state.projects.get_mut(&project_name) {
        if let Some(bs) = ps.branches.get_mut(&branch) {
            if let Some(ts) = bs.tasks.get_mut(&task) {
                ts.phase = Some("execute".to_string());
                ts.output_path = Some(output_file_str.clone());
            }
        }
    }

    // Start streaming watcher
    let config = app.config.clone();
    app.streams.start(
        StreamMeta {
            project: project_name.clone(),
            branch: branch.clone(),
            task: task.clone(),
        },
        output_file.clone(),
        config,
    );

    if let Err(e) = app.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({
        "project": project_name,
        "branch": branch,
        "task": task,
        "status": "executing",
    }))
}

/// Handle task completion notification from `opera notify`.
/// Expects: { project, branch, task, phase, output, sessionId? }
pub async fn handle_task_completed(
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
    let phase = payload.get("phase").and_then(|v| v.as_str()).unwrap_or("unknown");
    let session_id = payload.get("sessionId").and_then(|v| v.as_str());

    let mut app = app_state.lock().await;

    // Stop the streaming watcher
    app.streams.stop(&project_name, &branch, &task);

    // Update task state with session ID
    if let Some(ps) = app.state.projects.get_mut(&project_name) {
        if let Some(bs) = ps.branches.get_mut(&branch) {
            if let Some(ts) = bs.tasks.get_mut(&task) {
                ts.phase = None; // Phase completed
                if let Some(sid) = session_id {
                    match phase {
                        "plan" => ts.planner_session_id = Some(sid.to_string()),
                        "execute" => ts.executor_session_id = Some(sid.to_string()),
                        _ => {}
                    }
                }
            }
        }
    }

    if let Err(e) = app.persist() {
        eprintln!("Failed to persist state after task completion: {e}");
    }

    // Forward to bot
    let config = app.config.clone();
    drop(app);

    crate::state::notify_bot(&config, "task:completed", payload).await;

    SocketResponse::success_empty()
}
