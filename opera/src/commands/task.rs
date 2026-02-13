use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::AppState;

pub async fn handle_create(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("task:create — create tmux window for task in branch session")
}

pub async fn handle_remove(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("task:remove — kill tmux window, clean up task state")
}

pub async fn handle_list(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("task:list — return tasks for a branch with status")
}

pub async fn handle_claude_spawn(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("claude:spawn — send-keys claude code command into task window")
}

pub async fn handle_claude_stop(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("claude:stop — send SIGINT to claude process in task window")
}
