use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Mutex;

use crate::commands;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketRequest {
    pub command: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SocketResponse {
    pub fn success(data: serde_json::Value) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn success_empty() -> Self {
        Self {
            ok: true,
            data: None,
            error: None,
        }
    }

    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

/// Client: send a command to the server and return the response.
pub async fn send_command(socket_path: &Path, request: &SocketRequest) -> Result<SocketResponse> {
    let mut stream = UnixStream::connect(socket_path)
        .await
        .with_context(|| format!("Failed to connect to server at {}", socket_path.display()))?;

    let mut line = serde_json::to_string(request).context("Failed to serialize request")?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .await
        .context("Failed to write to socket")?;
    stream.flush().await.context("Failed to flush socket")?;

    let reader = BufReader::new(&mut stream);
    let mut lines = reader.lines();
    let response_line = lines
        .next_line()
        .await
        .context("Failed to read response")?
        .context("Server closed connection without response")?;

    let response: SocketResponse =
        serde_json::from_str(&response_line).context("Failed to parse server response")?;
    Ok(response)
}

/// Server: listen on socket, dispatch commands via commands::dispatch.
pub async fn start_server(
    socket_path: &Path,
    app_state: Arc<Mutex<AppState>>,
) -> Result<()> {
    // Remove stale socket file if it exists
    if socket_path.exists() {
        std::fs::remove_file(socket_path)
            .with_context(|| format!("Failed to remove stale socket {}", socket_path.display()))?;
    }

    // Ensure parent directory exists
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create socket dir {}", parent.display()))?;
    }

    let listener = UnixListener::bind(socket_path)
        .with_context(|| format!("Failed to bind socket at {}", socket_path.display()))?;

    // Restrict socket to owner-only access
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(socket_path, perms)
            .with_context(|| format!("Failed to set socket permissions on {}", socket_path.display()))?;
    }

    eprintln!("opera-server listening on {}", socket_path.display());

    loop {
        let (stream, _addr) = listener.accept().await.context("Failed to accept connection")?;
        let state = Arc::clone(&app_state);
        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, state).await {
                eprintln!("Connection error: {e:#}");
            }
        });
    }
}

async fn handle_connection(
    stream: UnixStream,
    app_state: Arc<Mutex<AppState>>,
) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let buf_reader = BufReader::new(reader);
    let mut lines = buf_reader.lines();

    while let Some(line) = lines.next_line().await.context("Failed to read line")? {
        let request: SocketRequest = match serde_json::from_str(&line) {
            Ok(req) => req,
            Err(e) => {
                let resp = SocketResponse::error(format!("Invalid request: {e}"));
                let mut out = serde_json::to_string(&resp)?;
                out.push('\n');
                writer.write_all(out.as_bytes()).await?;
                continue;
            }
        };

        let response = commands::dispatch(&request, &app_state).await;

        let mut out = serde_json::to_string(&response)?;
        out.push('\n');
        writer.write_all(out.as_bytes()).await?;
        writer.flush().await?;
    }

    Ok(())
}
