use std::sync::Arc;
use tokio::sync::Mutex;

use crate::config;
use crate::socket::SocketResponse;
use crate::state::AppState;
use crate::tmux;

pub async fn handle_get(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let app = app_state.lock().await;

    let pid = std::process::id();
    let socket_path = format!(
        "{}/opera.sock",
        config::expand_tilde(&app.config.socket_dir)
    );

    let afk = app.state.afk.is_some();

    let projects: Vec<serde_json::Value> = app
        .config
        .projects
        .iter()
        .map(|(name, cfg)| {
            let state = app.state.projects.get(name);
            let status = state
                .map(|s| format!("{:?}", s.status).to_lowercase())
                .unwrap_or_else(|| "stopped".to_string());
            let tmux_running = state.map(|s| s.tmux_socket.is_some()).unwrap_or(false)
                && tmux::socket_exists(name);

            let branches: Vec<serde_json::Value> = state
                .map(|s| {
                    s.branches
                        .values()
                        .map(|b| {
                            let branch_status =
                                format!("{:?}", b.status).to_lowercase();
                            let task_count = b.tasks.len();
                            let worktree = b
                                .worktree_path
                                .as_ref()
                                .map(|p| p.to_string_lossy().to_string())
                                .unwrap_or_else(|| cfg.root.clone());
                            serde_json::json!({
                                "name": b.name,
                                "status": branch_status,
                                "tasks": task_count,
                                "worktreePath": worktree,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            serde_json::json!({
                "name": name,
                "status": status,
                "tmuxRunning": tmux_running,
                "root": cfg.root,
                "branches": branches,
            })
        })
        .collect();

    SocketResponse::success(serde_json::json!({
        "server": {
            "pid": pid,
            "socket": socket_path,
        },
        "afk": afk,
        "projects": projects,
    }))
}
