use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::config::OperaConfig;

// --- Enums ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ProjectStatus {
    Active,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum BranchStatus {
    Active,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ClaudeMode {
    Auto,
    Interactive,
}

// --- State structs ---

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskState {
    pub name: String,
    pub tmux_window: Option<String>,
    pub claude_session_id: Option<String>,
    pub mode: ClaudeMode,
    /// Session ID from the planning phase (for --resume on re-plan or execute)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planner_session_id: Option<String>,
    /// Session ID from the execution phase
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor_session_id: Option<String>,
    /// Current pipeline phase: "plan" or "execute"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Path to the .ndjson output file for the current phase
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchState {
    pub name: String,
    pub worktree_path: Option<PathBuf>,
    pub tmux_session: Option<String>,
    pub tasks: HashMap<String, TaskState>,
    pub status: BranchStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectState {
    pub name: String,
    pub root_dir: PathBuf,
    pub tmux_socket: Option<String>,
    pub branches: HashMap<String, BranchState>,
    pub status: ProjectStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmuxSessionSnapshot {
    pub session_name: String,
    pub windows: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AfkSnapshot {
    pub sessions: Vec<TmuxSessionSnapshot>,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperaState {
    pub projects: HashMap<String, ProjectState>,
    pub afk: Option<AfkSnapshot>,
}

impl Default for OperaState {
    fn default() -> Self {
        Self {
            projects: HashMap::new(),
            afk: None,
        }
    }
}

// --- AppState ---

pub struct AppState {
    pub config: OperaConfig,
    pub state: OperaState,
    pub streams: crate::stream::StreamRegistry,
    state_path: PathBuf,
}

impl AppState {
    pub fn new(config: OperaConfig, state: OperaState, state_path: PathBuf) -> Self {
        Self {
            config,
            state,
            streams: crate::stream::StreamRegistry::new(),
            state_path,
        }
    }

    pub fn persist(&self) -> Result<()> {
        if let Some(parent) = self.state_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create state dir {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(&self.state)
            .context("Failed to serialize state")?;
        std::fs::write(&self.state_path, json)
            .with_context(|| format!("Failed to write state to {}", self.state_path.display()))?;
        Ok(())
    }
}

pub fn state_path(config: &OperaConfig) -> PathBuf {
    PathBuf::from(&config.socket_dir).join("state.json")
}

pub fn load_state(config: &OperaConfig) -> Result<OperaState> {
    let path = state_path(config);
    if !path.exists() {
        return Ok(OperaState::default());
    }
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read state from {}", path.display()))?;
    let state: OperaState =
        serde_json::from_str(&contents).context("Failed to parse state.json")?;
    Ok(state)
}

pub fn build_app_state(config: OperaConfig) -> Result<Arc<Mutex<AppState>>> {
    let opera_state = load_state(&config)?;
    let path = state_path(&config);
    let app = AppState::new(config, opera_state, path);
    Ok(Arc::new(Mutex::new(app)))
}

pub async fn send_to_bot(config: &OperaConfig, command: &str, payload: &serde_json::Value) -> Result<crate::socket::SocketResponse> {
    let socket_path = std::path::Path::new(&config.bot_socket);
    let request = crate::socket::SocketRequest {
        command: command.to_string(),
        payload: payload.clone(),
    };
    crate::socket::send_command(socket_path, &request).await
}

pub async fn notify_bot(config: &OperaConfig, command: &str, payload: &serde_json::Value) {
    match send_to_bot(config, command, payload).await {
        Ok(resp) => {
            if !resp.ok {
                eprintln!("Bot returned error for {command}: {}", resp.error.unwrap_or_default());
            }
        }
        Err(e) => {
            eprintln!("Failed to notify bot ({command}): {e:#}");
        }
    }
}
