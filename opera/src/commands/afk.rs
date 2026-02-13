use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::AppState;

pub async fn handle_afk_enter(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("afk:enter — snapshot tmux state, switch all tasks to auto mode")
}

pub async fn handle_atk_enter(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("atk:enter — restore tmux state from snapshot, resume interactive")
}
