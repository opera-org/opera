use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::{notify_bot, send_to_bot, AfkSnapshot, AppState};

pub async fn handle_afk_enter(
    _payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    // Collect everything we need under the lock, then release it
    let (config, project_branches, already_afk) = {
        let locked = app_state.lock().await;

        if locked.state.afk.is_some() {
            return SocketResponse::error("Already in AFK mode. Run `opera atk` first.");
        }

        let config = locked.config.clone();
        let project_branches: Vec<(String, Vec<String>)> = config
            .projects
            .iter()
            .map(|(name, cfg)| {
                let branches = locked
                    .state
                    .projects
                    .get(name)
                    .map(|ps| {
                        ps.branches
                            .keys()
                            .filter(|b| *b != &cfg.default_branch)
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                (name.clone(), branches)
            })
            .collect();

        (config, project_branches, false)
    };
    // Lock is now released — safe to make async bot calls

    if already_afk {
        return SocketResponse::error("Already in AFK mode. Run `opera atk` first.");
    }

    let mut results = Vec::new();

    for (name, branches) in &project_branches {
        let payload = serde_json::json!({ "projectName": name });
        match send_to_bot(&config, "project:create", &payload).await {
            Ok(resp) if resp.ok => {
                let status = resp
                    .data
                    .as_ref()
                    .and_then(|d| d["status"].as_str())
                    .unwrap_or("unknown");

                // Sync existing branches to the bot
                for branch in branches {
                    notify_bot(
                        &config,
                        "branch:created",
                        &serde_json::json!({
                            "projectName": name,
                            "branchName": branch,
                        }),
                    )
                    .await;
                }

                if let Some(data) = &resp.data {
                    results.push(serde_json::json!({
                        "project": name,
                        "status": status,
                        "deepLink": data.get("deepLink"),
                        "branchesSynced": branches.len(),
                    }));
                } else {
                    results.push(serde_json::json!({
                        "project": name,
                        "status": "ok",
                        "branchesSynced": branches.len(),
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

    // Re-acquire lock to set AFK and persist
    {
        let mut locked = app_state.lock().await;
        locked.state.afk = Some(AfkSnapshot {
            sessions: vec![],
            timestamp,
        });

        if let Err(e) = locked.persist() {
            return SocketResponse::error(format!("Failed to persist state: {e}"));
        }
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
