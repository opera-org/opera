use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::AppState;

pub async fn handle_create(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("branch:create — git worktree add, tmux session, setup")
}

pub async fn handle_start(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("branch:start — attach/switch to branch tmux session")
}

pub async fn handle_remove(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("branch:remove — kill tmux session, remove worktree")
}

pub async fn handle_list(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("branch:list — return branches for a project with status")
}
