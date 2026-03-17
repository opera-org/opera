use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

use crate::config::OperaConfig;
use crate::state::notify_bot;

/// Metadata for a streaming session.
#[derive(Debug, Clone)]
pub struct StreamMeta {
    pub project: String,
    pub branch: String,
    pub task: String,
}

/// Registry of active streaming watchers, keyed by "project/branch/task".
pub struct StreamRegistry {
    watchers: std::collections::HashMap<String, CancellationToken>,
}

impl StreamRegistry {
    pub fn new() -> Self {
        Self {
            watchers: std::collections::HashMap::new(),
        }
    }

    fn key(project: &str, branch: &str, task: &str) -> String {
        format!("{project}/{branch}/{task}")
    }

    /// Start a streaming watcher for the given output file.
    /// Returns immediately — the watcher runs as a background tokio task.
    pub fn start(
        &mut self,
        meta: StreamMeta,
        output_path: PathBuf,
        config: OperaConfig,
    ) {
        let key = Self::key(&meta.project, &meta.branch, &meta.task);

        // Cancel any existing watcher for this task
        if let Some(token) = self.watchers.remove(&key) {
            token.cancel();
        }

        let token = CancellationToken::new();
        let child_token = token.clone();
        self.watchers.insert(key, token);

        tokio::spawn(async move {
            stream_watcher(output_path, child_token, &config, &meta).await;
        });
    }

    /// Stop the streaming watcher for a given task.
    pub fn stop(&mut self, project: &str, branch: &str, task: &str) {
        let key = Self::key(project, branch, task);
        if let Some(token) = self.watchers.remove(&key) {
            token.cancel();
        }
    }

    /// Stop all watchers (e.g., on shutdown).
    pub fn stop_all(&mut self) {
        for (_, token) in self.watchers.drain() {
            token.cancel();
        }
    }
}

/// Background task that polls an .ndjson output file and sends incremental
/// text updates to the bot via the bot socket.
async fn stream_watcher(
    output_path: PathBuf,
    cancel: CancellationToken,
    config: &OperaConfig,
    meta: &StreamMeta,
) {
    let mut last_pos: usize = 0;
    let mut accumulated_text = String::new();
    let mut last_sent_len: usize = 0;
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
    // Don't send the first tick immediately — give Claude a moment to start
    interval.tick().await;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = interval.tick() => {
                // Check file size before reading (50 MB limit)
                const MAX_FILE_SIZE: u64 = 50 * 1024 * 1024;
                match tokio::fs::metadata(&output_path).await {
                    Ok(m) if m.len() > MAX_FILE_SIZE => {
                        eprintln!(
                            "[stream] Output file {} exceeds {} MB limit, stopping watcher",
                            output_path.display(),
                            MAX_FILE_SIZE / (1024 * 1024),
                        );
                        break;
                    }
                    Err(_) => continue, // File doesn't exist yet
                    _ => {}
                }

                let content = match tokio::fs::read_to_string(&output_path).await {
                    Ok(c) => c,
                    Err(_) => continue, // Read error
                };

                if content.len() <= last_pos {
                    continue; // No new content
                }

                let new_content = &content[last_pos..];

                // Only process up to the last complete newline to avoid
                // parsing partial lines mid-write
                let last_newline = match new_content.rfind('\n') {
                    Some(pos) => pos,
                    None => continue, // No complete line yet
                };
                let complete = &new_content[..=last_newline];
                last_pos += last_newline + 1;

                // Parse stream-json lines and extract text
                for line in complete.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }

                    if let Ok(event) = serde_json::from_str::<serde_json::Value>(line) {
                        if let Some(text) = extract_text_delta(&event) {
                            accumulated_text.push_str(text);
                        }
                        // Also capture tool use for progress display
                        if let Some(tool_info) = extract_tool_use(&event) {
                            accumulated_text.push_str(&format!("\n> {tool_info}\n"));
                        }
                    }
                }

                // Only send if we have new text since last send
                if accumulated_text.len() > last_sent_len {
                    last_sent_len = accumulated_text.len();
                    notify_bot(
                        config,
                        "task:stream",
                        &serde_json::json!({
                            "project": meta.project,
                            "branch": meta.branch,
                            "task": meta.task,
                            "text": accumulated_text,
                        }),
                    )
                    .await;
                }
            }
        }
    }
}

/// Extract text from a stream-json text_delta event.
fn extract_text_delta(event: &serde_json::Value) -> Option<&str> {
    // Claude Code stream-json format:
    // {"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"..."}]}}
    // Or content_block_delta style:
    // {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"..."}}

    // Try content_block_delta format
    if event.get("type").and_then(|t| t.as_str()) == Some("content_block_delta") {
        return event
            .get("delta")
            .and_then(|d| d.get("text"))
            .and_then(|t| t.as_str());
    }

    // Try assistant message format (full message with content array)
    if event.get("type").and_then(|t| t.as_str()) == Some("assistant") {
        if let Some(content) = event
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
        {
            for item in content {
                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                    return item.get("text").and_then(|t| t.as_str());
                }
            }
        }
    }

    // Note: we intentionally skip "result" events here — the result text
    // is a duplicate of the assistant message content already extracted above.

    None
}

/// Extract tool use information for progress display.
fn extract_tool_use(event: &serde_json::Value) -> Option<String> {
    // Look for tool_use content blocks
    if event.get("type").and_then(|t| t.as_str()) == Some("content_block_start") {
        if let Some(block) = event.get("content_block") {
            if block.get("type").and_then(|t| t.as_str()) == Some("tool_use") {
                let tool_name = block.get("name").and_then(|n| n.as_str()).unwrap_or("unknown");
                return Some(format!("Using {tool_name}..."));
            }
        }
    }

    None
}

/// Parse an .ndjson stream output file and extract the accumulated text content.
/// Used by the completion handler to get the final output.
pub fn parse_stream_output(content: &str) -> (String, Option<String>) {
    let mut accumulated_text = String::new();
    let mut session_id: Option<String> = None;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        if let Ok(event) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(text) = extract_text_delta(&event) {
                accumulated_text.push_str(text);
            }

            // Extract session_id from result or system events
            if session_id.is_none() {
                if let Some(sid) = event.get("session_id").and_then(|s| s.as_str()) {
                    session_id = Some(sid.to_string());
                }
                // Also check nested message
                if let Some(sid) = event
                    .get("message")
                    .and_then(|m| m.get("session_id"))
                    .and_then(|s| s.as_str())
                {
                    session_id = Some(sid.to_string());
                }
            }
        }
    }

    (accumulated_text, session_id)
}
