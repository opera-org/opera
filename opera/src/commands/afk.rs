use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::{send_to_bot, AfkSnapshot, AppState};

pub async fn handle_afk_enter(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let mut locked = app_state.lock().await;

    if locked.state.afk.is_some() {
        return SocketResponse::error("Already in AFK mode. Run `opera atk` first.");
    }

    let config = locked.config.clone();
    let mut results = Vec::new();

    for name in config.projects.keys() {
        let payload = serde_json::json!({ "projectName": name });
        match send_to_bot(&config, "project:create", &payload).await {
            Ok(resp) if resp.ok => {
                if let Some(data) = &resp.data {
                    results.push(serde_json::json!({
                        "project": name,
                        "status": data["status"].as_str().unwrap_or("unknown"),
                        "deepLink": data.get("deepLink"),
                    }));
                } else {
                    results.push(serde_json::json!({
                        "project": name,
                        "status": "ok",
                    }));
                }
            }
            Ok(resp) => {
                results.push(serde_json::json!({
                    "project": name,
                    "status": "error",
                    "error": resp.error.unwrap_or_default(),
                }));
            }
            Err(e) => {
                results.push(serde_json::json!({
                    "project": name,
                    "status": "error",
                    "error": format!("Bot unreachable: {e:#}"),
                }));
            }
        }
    }

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    locked.state.afk = Some(AfkSnapshot {
        sessions: vec![],
        timestamp,
    });

    if let Err(e) = locked.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success(serde_json::json!({ "projects": results }))
}

pub async fn handle_atk_enter(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let mut locked = app_state.lock().await;

    if locked.state.afk.is_none() {
        return SocketResponse::error("Not in AFK mode.");
    }

    locked.state.afk = None;

    if let Err(e) = locked.persist() {
        return SocketResponse::error(format!("Failed to persist state: {e}"));
    }

    SocketResponse::success_empty()
}
