use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::AppState;

pub async fn handle_reload(
    _payload: &serde_json::Value,
    _app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    todo!("config:reload — re-read opera.json, update AppState.config")
}
