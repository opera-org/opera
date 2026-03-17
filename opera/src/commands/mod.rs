pub mod afk;
pub mod branch;
pub mod config;
pub mod git_ops;
pub mod project;
pub mod status;
pub mod task;

use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::{SocketRequest, SocketResponse};
use crate::state::AppState;

pub async fn dispatch(
    request: &SocketRequest,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    match request.command.as_str() {
        // Project commands
        "project:init" => project::handle_init(&request.payload, app_state).await,
        "project:remove" => project::handle_remove(&request.payload, app_state).await,
        "project:list" => project::handle_list(&request.payload, app_state).await,
        "project:start" => project::handle_start(&request.payload, app_state).await,

        // Branch commands
        "branch:create" => branch::handle_create(&request.payload, app_state).await,
        "branch:start" => branch::handle_start(&request.payload, app_state).await,
        "branch:remove" => branch::handle_remove(&request.payload, app_state).await,
        "branch:prune" => branch::handle_prune(&request.payload, app_state).await,
        "branch:list" => branch::handle_list(&request.payload, app_state).await,

        // Task commands
        "task:create" => task::handle_create(&request.payload, app_state).await,
        "task:remove" => task::handle_remove(&request.payload, app_state).await,
        "task:list" => task::handle_list(&request.payload, app_state).await,

        // Claude commands (interactive — for CLI usage)
        "claude:spawn" => task::handle_claude_spawn(&request.payload, app_state).await,
        "claude:stop" => task::handle_claude_stop(&request.payload, app_state).await,

        // Claude commands (headless — for TG bot pipeline)
        "claude:spawn-plan" => task::handle_claude_spawn_plan(&request.payload, app_state).await,
        "claude:spawn-execute" => task::handle_claude_spawn_execute(&request.payload, app_state).await,
        "task:completed" => task::handle_task_completed(&request.payload, app_state).await,

        // Status
        "status:get" => status::handle_get(&request.payload, app_state).await,

        // AFK/ATK
        "afk:enter" => afk::handle_afk_enter(&request.payload, app_state).await,
        "atk:enter" => afk::handle_atk_enter(&request.payload, app_state).await,

        // Config
        "config:reload" => config::handle_reload(&request.payload, app_state).await,

        // Git operations (for TG bot pipeline)
        "git:diff" => git_ops::handle_diff(&request.payload, app_state).await,
        "git:files" => git_ops::handle_files(&request.payload, app_state).await,
        "git:stage" => git_ops::handle_stage(&request.payload, app_state).await,
        "git:commit" => git_ops::handle_commit(&request.payload, app_state).await,
        "git:push" => git_ops::handle_push(&request.payload, app_state).await,

        _ => SocketResponse::error(format!("Unknown command: {}", request.command)),
    }
}
