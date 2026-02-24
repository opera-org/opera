# Config Schema

## Location

Opera config lives at `~/.config/opera/opera.json` (following XDG Base Directory spec).

If `$XDG_CONFIG_HOME` is set, use `$XDG_CONFIG_HOME/opera/opera.json` instead.

## Full Schema

```jsonc
{
  // Project definitions
  "projects": {
    "<project-name>": {
      // Absolute path to the project's main worktree (root directory)
      "root": "string (required)",

      // tmux windows to create in each branch session
      // Default: ["claude", "editor", "shell"]
      "windows": ["string"],

      // .env file paths to copy from main to new worktrees
      // Default: []
      "envFiles": ["string"],

      // Default git branch name
      // Default: "main"
      "defaultBranch": "string",

      // Shell command to run after creating a new worktree (optional)
      "setupCommand": "string (optional)",

      // Claude permissions mode (optional)
      // "interactive" (default) — Claude runs normally, asks for permissions
      // "auto" — Claude runs with --dangerously-skip-permissions
      "claudeMode": "string (optional, default: \"interactive\")"
    }
  },

  // Path to the bot's Unix socket (for opera server → bot communication)
  // Default: "~/.local/share/opera/bot.sock"
  // Decoupled from telegram config — always works, no auth needed
  "botSocket": "string",

  // Telegram bot configuration (optional — needed for future automated group creation)
  "telegram": {
    // Bot token from @BotFather
    "botToken": "string (required if telegram block present)",

    // Telegram chat ID for general notifications (e.g. desktop notifications)
    "chatId": "number (required if telegram block present)",

    // Topic ID within the chat for threaded notifications (optional)
    "topicId": "number (optional)"
  },

  // Anthropic API key for Claude Code instances
  "anthropicApiKey": "string (optional)",

  // Directory for Unix socket files and state
  // Default: "~/.local/share/opera"
  "socketDir": "string",

  // Log level for Opera Server
  // Default: "info"
  // Options: "debug", "info", "warn", "error"
  "logLevel": "string"
}
```

## Validation Rules

- **Project names**: Must match `^[a-z0-9][a-z0-9-]*[a-z0-9]$` (lowercase slug, no leading/trailing hyphens)
- **root**: Must be an absolute path (after `~` expansion). Must exist on disk.
- **windows**: Non-empty array of strings. Each string must be a valid tmux window name.
- **envFiles**: Paths to .env files. Relative to root.
- **defaultBranch**: Non-empty string, valid git branch name.
- **setupCommand**: Optional shell command to run after creating a new worktree.
- **botToken**: Must match Telegram bot token format (`\d+:[A-Za-z0-9_-]+`).
- **allowedUsers**: Array of positive integers (Telegram user IDs).
- **socketDir**: Valid directory path. Created if it doesn't exist.
- **logLevel**: One of `debug`, `info`, `warn`, `error`.

## Rust Validation

In the Rust server, config validation uses `serde` for deserialization with custom validation:

```rust
#[derive(Debug, Deserialize, Serialize)]
pub struct OperaConfig {
    pub projects: HashMap<String, ProjectConfig>,
    #[serde(default = "default_bot_socket")]
    pub bot_socket: String,  // top-level, decoupled from TelegramConfig
    pub telegram: Option<TelegramConfig>,
    pub anthropic_api_key: Option<String>,
    #[serde(default = "default_socket_dir")]
    pub socket_dir: PathBuf,
    #[serde(default = "default_log_level")]
    pub log_level: LogLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectConfig {
    pub root: String,
    #[serde(default = "default_default_branch")]
    pub default_branch: String,
    #[serde(default = "default_windows")]
    pub windows: Vec<WindowEntry>,  // Default: ["claude", "editor", "shell"]
    #[serde(default)]
    pub env_files: Vec<String>,
    #[serde(default)]
    pub setup_command: Option<String>,
    #[serde(default)]
    pub claude_mode: ClaudePermissions,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ClaudePermissions {
    Interactive,  // default — Claude asks for permissions
    Auto,         // Claude runs with --dangerously-skip-permissions
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramConfig {
    pub bot_token: String,
    pub chat_id: i64,
    #[serde(default)]
    pub topic_id: Option<i64>,
}
```

Note: Use `#[serde(rename_all = "camelCase")]` to match the JSON camelCase convention while
using Rust's snake_case.

## Auto-Reload

The Opera server watches `opera.json` for changes using the `notify` crate:

1. Set up `RecommendedWatcher` on `~/.config/opera/opera.json`
2. Debounce events (500ms) to avoid rapid reloads during editor saves
3. On change: re-read and validate config
4. If valid: update in-memory config, log change
5. If invalid: log error, keep previous config
6. Projects can be added/removed dynamically via config edit

```rust
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::time::Duration;

// Debounced watcher setup
let (tx, rx) = std::sync::mpsc::channel();
let mut watcher = RecommendedWatcher::new(tx, notify::Config::default()
    .with_poll_interval(Duration::from_secs(1)))?;
watcher.watch(&config_path, RecursiveMode::NonRecursive)?;
```

## Migration from `.env`

The existing `telegram-bot/` uses a `.env` file with `OPERA_SOCKET_PATH`, `TG_BOT_TOKEN`, etc.
Migration path:

1. Opera server reads `opera.json` and passes relevant config to bot server via socket command
   or environment variables when spawning it
2. Bot server continues to read its own `.env` for now
3. Gradually, bot server config migrates to receive values from Opera server at startup
4. Eventually, bot server reads from a shared config location or receives all config via IPC

For now, both config systems coexist. The bot's `.env` is authoritative for the bot.

## Example

See [../assets/opera.example.json](../assets/opera.example.json) for a complete annotated example.
