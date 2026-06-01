use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowConfig {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WindowEntry {
    Simple(String),
    Config(WindowConfig),
}

impl From<String> for WindowEntry {
    fn from(s: String) -> Self {
        WindowEntry::Simple(s)
    }
}

impl From<&str> for WindowEntry {
    fn from(s: &str) -> Self {
        WindowEntry::Simple(s.to_string())
    }
}

impl WindowEntry {
    pub fn name(&self) -> &str {
        match self {
            WindowEntry::Simple(s) => s,
            WindowEntry::Config(c) => &c.name,
        }
    }

    pub fn command(&self) -> Option<&str> {
        match self {
            WindowEntry::Simple(_) => None,
            WindowEntry::Config(c) => c.command.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperaConfig {
    pub projects: HashMap<String, ProjectConfig>,

    #[serde(default = "default_socket_dir")]
    pub socket_dir: String,

    #[serde(default = "default_bot_socket")]
    pub bot_socket: String,

    #[serde(default)]
    pub telegram: Option<TelegramConfig>,

    #[serde(default = "default_log_level")]
    pub log_level: LogLevel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ClaudePermissions {
    Interactive,
    Auto,
}

impl Default for ClaudePermissions {
    fn default() -> Self {
        ClaudePermissions::Interactive
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfig {
    pub root: String,

    #[serde(default = "default_default_branch")]
    pub default_branch: String,

    #[serde(default = "default_windows")]
    pub windows: Vec<WindowEntry>,

    #[serde(default)]
    pub env_files: Vec<String>,

    #[serde(default)]
    pub setup_command: Option<String>,

    #[serde(default)]
    pub claude_mode: ClaudePermissions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramConfig {
    pub bot_token: String,
    pub chat_id: i64,

    #[serde(default)]
    pub topic_id: Option<i64>,

    #[serde(default = "default_bot_socket")]
    pub bot_socket: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// Default data directory for the server socket and `state.json`.
///
/// Honors `OPERA_CONFIG_DIR`: when set, config, socket, and state all live in
/// that single directory (one knob, like `CLAUDE_CONFIG_DIR`). When unset, the
/// legacy `~/.local/share/opera` is returned unchanged. The returned string may
/// be tilde-prefixed; callers expand it via [`expand_tilde`] (as `load_config`
/// already does for a user-set `socketDir`).
pub fn default_socket_dir() -> String {
    match opera_config_dir() {
        Some(dir) => dir.to_string_lossy().into_owned(),
        None => "~/.local/share/opera".to_string(),
    }
}

fn default_default_branch() -> String {
    "main".to_string()
}

fn default_windows() -> Vec<WindowEntry> {
    vec![
        WindowEntry::Simple("claude".to_string()),
        WindowEntry::Simple("editor".to_string()),
        WindowEntry::Simple("shell".to_string()),
    ]
}

fn default_log_level() -> LogLevel {
    LogLevel::Info
}

/// Default Telegram bot socket: `<data dir>/bot.sock`, following
/// [`default_socket_dir`] (and thus `OPERA_CONFIG_DIR`).
pub fn default_bot_socket() -> String {
    format!("{}/bot.sock", default_socket_dir())
}

/// Read and tilde-expand `OPERA_CONFIG_DIR`, if set to a non-empty value.
///
/// This single env hook is what isolates opera per context: config, socket,
/// state, the server instance, and the config-file watcher all derive from
/// `config_path()`/`default_socket_dir()`, so relocating the base directory
/// moves the whole world together. When unset, every path falls back to its
/// legacy default unchanged.
fn opera_config_dir() -> Option<PathBuf> {
    let raw = std::env::var("OPERA_CONFIG_DIR").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(expand_tilde(trimmed)))
}

/// Base directory holding `opera.json`: `$OPERA_CONFIG_DIR` if set, else the
/// legacy `~/.config/opera`.
fn config_base_dir() -> Result<PathBuf> {
    if let Some(dir) = opera_config_dir() {
        return Ok(dir);
    }
    let home = dirs::home_dir().context("Could not determine home directory")?;
    Ok(home.join(".config").join("opera"))
}

pub fn config_path() -> Result<PathBuf> {
    Ok(config_base_dir()?.join("opera.json"))
}

pub fn load_config() -> Result<OperaConfig> {
    let path = config_path()?;
    let contents = std::fs::read_to_string(&path)
        .with_context(|| format!("Failed to read config at {}", path.display()))?;
    let mut config: OperaConfig =
        serde_json::from_str(&contents).context("Failed to parse opera.json")?;

    // Expand tildes in paths
    config.socket_dir = expand_tilde(&config.socket_dir);
    config.bot_socket = expand_tilde(&config.bot_socket);
    for project in config.projects.values_mut() {
        project.root = expand_tilde(&project.root);
    }
    if let Some(ref mut tg) = config.telegram {
        tg.bot_socket = expand_tilde(&tg.bot_socket);
    }

    Ok(config)
}

pub fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().to_string();
        }
    }
    path.to_string()
}

pub fn validate_config(config: &OperaConfig) -> Result<()> {
    for (name, project) in &config.projects {
        // Validate project name is a valid slug
        if name.is_empty() || !name.chars().next().unwrap().is_alphanumeric() {
            anyhow::bail!("Invalid project name '{name}': must start with alphanumeric");
        }
        if !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            anyhow::bail!(
                "Invalid project name '{name}': must contain only alphanumeric, hyphens, underscores"
            );
        }

        // Validate root directory exists
        let root = std::path::Path::new(&project.root);
        if !root.exists() {
            anyhow::bail!(
                "Project '{name}' root directory does not exist: {}",
                project.root
            );
        }

        // Validate windows are non-empty strings
        for window in &project.windows {
            if window.name().trim().is_empty() {
                anyhow::bail!("Project '{name}' has an empty window name");
            }
        }
    }

    Ok(())
}

pub fn reload_config() -> Result<OperaConfig> {
    let config = load_config()?;
    validate_config(&config)?;
    Ok(config)
}

pub fn write_config(config: &OperaConfig) -> Result<()> {
    let path = config_path()?;

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create config dir {}", parent.display()))?;
    }

    let json = serde_json::to_string_pretty(config)
        .context("Failed to serialize config")?;
    std::fs::write(&path, json)
        .with_context(|| format!("Failed to write config to {}", path.display()))?;

    Ok(())
}
