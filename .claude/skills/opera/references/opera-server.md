# Opera Server

The Opera Server is a Rust daemon that orchestrates all system operations. It manages state,
handles CLI requests via Unix socket, and communicates with the Bot Server for TG integration.

## Binary Structure

Entry point: `opera/src/bin/opera-server.rs`

```rust
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. Load config from ~/.config/opera/opera.json
    // 2. Load or initialize state from ~/.local/share/opera/state.json
    // 3. Start config file watcher
    // 4. Bind Unix socket at <socketDir>/opera-server.sock
    // 5. Accept connections, dispatch commands
    // 6. Handle SIGTERM/SIGINT for graceful shutdown
}
```

## State Management

### State File

Location: `~/.local/share/opera/state.json` (or `$XDG_DATA_HOME/opera/state.json`).

Written on every mutation. Read on startup.

### Rust State Structs

```rust
use std::collections::HashMap;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct OperaState {
    pub projects: HashMap<String, ProjectState>,
    pub afk_state: Option<AfkSnapshot>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProjectState {
    pub name: String,
    pub root_dir: PathBuf,
    pub tmux_socket: String,
    pub branches: HashMap<String, BranchState>,
    pub status: ProjectStatus,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ProjectStatus {
    Active,
    Stopped,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BranchState {
    pub name: String,
    pub worktree_path: PathBuf,
    pub tmux_session: String,
    pub tasks: HashMap<String, TaskState>,
    pub status: BranchStatus,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum BranchStatus {
    Active,
    Stopped,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TaskState {
    pub name: String,
    pub tmux_window: String,
    pub claude_session_id: Option<String>,
    pub mode: ClaudeMode,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ClaudeMode {
    Plan,
    Execute,
    Idle,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AfkSnapshot {
    pub timestamp: u64,
    pub tmux_sessions: Vec<TmuxSessionSnapshot>,
    pub scoped_projects: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TmuxSessionSnapshot {
    pub project: String,
    pub socket: String,
    pub sessions: Vec<String>,
    pub active_windows: HashMap<String, String>,
}
```

## Socket Server

The server uses `tokio::net::UnixListener` for async socket handling:

```rust
use tokio::net::UnixListener;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

async fn run_server(socket_path: &Path, state: Arc<Mutex<AppState>>) -> anyhow::Result<()> {
    // Remove stale socket file
    let _ = std::fs::remove_file(socket_path);

    let listener = UnixListener::bind(socket_path)?;

    loop {
        let (stream, _) = listener.accept().await?;
        let state = state.clone();
        tokio::spawn(async move {
            handle_connection(stream, state).await;
        });
    }
}
```

### Command Dispatch

Commands are dispatched via a match on the `command` field:

```rust
#[derive(Debug, Deserialize)]
struct SocketRequest {
    command: String,
    payload: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct SocketResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

async fn dispatch(req: SocketRequest, state: &mut AppState) -> SocketResponse {
    match req.command.as_str() {
        // Project commands
        "project:init" => handle_project_init(req.payload, state).await,
        "project:remove" => handle_project_remove(req.payload, state).await,
        "project:list" => handle_project_list(state).await,
        "project:start" => handle_project_start(req.payload, state).await,

        // Branch commands
        "branch:create" => handle_branch_create(req.payload, state).await,
        "branch:start" => handle_branch_start(req.payload, state).await,
        "branch:remove" => handle_branch_remove(req.payload, state).await,
        "branch:list" => handle_branch_list(req.payload, state).await,

        // Task commands
        "task:create" => handle_task_create(req.payload, state).await,
        "task:remove" => handle_task_remove(req.payload, state).await,
        "task:list" => handle_task_list(req.payload, state).await,

        // Claude commands
        "claude:spawn" => handle_claude_spawn(req.payload, state).await,
        "claude:stop" => handle_claude_stop(req.payload, state).await,

        // AFK/ATK commands
        "afk:enter" => handle_afk_enter(req.payload, state).await,
        "atk:enter" => handle_atk_enter(state).await,

        // Config commands
        "config:reload" => handle_config_reload(state).await,

        _ => SocketResponse {
            ok: false,
            data: None,
            error: Some(format!("Unknown command: {}", req.command)),
        },
    }
}
```

## AppState

The `AppState` struct wraps the persistent state, config, and runtime info:

```rust
pub struct AppState {
    pub config: OperaConfig,
    pub state: OperaState,
    pub state_path: PathBuf,
    pub bot_socket_path: Option<PathBuf>,
}

impl AppState {
    /// Persist state to disk after any mutation
    pub fn persist(&self) -> anyhow::Result<()> {
        let json = serde_json::to_string_pretty(&self.state)?;
        std::fs::write(&self.state_path, json)?;
        Ok(())
    }

    /// Send a command to the bot server (if connected)
    pub async fn send_to_bot(&self, command: &str, payload: serde_json::Value)
        -> anyhow::Result<SocketResponse>
    {
        let path = self.bot_socket_path.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Bot server not configured"))?;
        // Connect, send NDJSON, read response
        todo!()
    }
}
```

## Sequential Processing

Commands that mutate state are processed sequentially (via `Mutex<AppState>`) to prevent
race conditions. The tokio mutex ensures only one command handler modifies state at a time.

Read-only commands (like `*:list`) can technically run concurrently, but for simplicity,
all commands go through the same mutex initially.

## Health Checks

The server periodically checks if the bot server is reachable:

1. Attempt to connect to bot socket path
2. Send a no-op or ping command
3. If unreachable, log warning but continue operating
4. TG-dependent operations (afk sync, notifications) return errors if bot is down
