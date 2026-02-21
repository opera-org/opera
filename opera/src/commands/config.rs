use std::sync::Arc;
use tokio::sync::Mutex;

use crate::config;
use crate::socket::SocketResponse;
use crate::state::AppState;

pub async fn handle_reload(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    match config::reload_config() {
        Ok(new_config) => {
            let mut app = app_state.lock().await;
            app.config = new_config;
            SocketResponse::success(serde_json::json!({
                "status": "reloaded",
                "projects": app.config.projects.keys().collect::<Vec<_>>(),
            }))
        }
        Err(e) => SocketResponse::error(format!("Failed to reload config: {e:#}")),
    }
}
