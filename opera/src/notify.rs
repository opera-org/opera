use anyhow::{Context, Result};
use serde::Deserialize;
use std::io::Read;
use std::process::Command;

#[derive(Deserialize)]
struct HookPayload {
    hook_event_name: Option<String>,
    session_id: Option<String>,
    cwd: Option<String>,
    transcript_path: Option<String>,
    tool_name: Option<String>,
    tool_input: Option<serde_json::Value>,
    message: Option<String>,
}

struct TmuxContext {
    session: String,
    window: String,
    window_index: String,
    pane_id: String,
    /// The socket name parsed from $TMUX (e.g. "opera-myproject")
    socket_name: String,
}

/// Main entry point for `opera notify`. Reads hook payload from stdin and sends
/// a macOS notification via terminal-notifier, with tmux integration.
/// When `phase` is set ("plan" or "execute") and the hook event is "Stop",
/// also reads the output file and sends a `task:completed` notification
/// to the opera server for forwarding to the TG bot.
pub fn run_notify(
    cli_project: Option<String>,
    cli_branch: Option<String>,
    cli_task: Option<String>,
    cli_phase: Option<String>,
) -> Result<()> {
    // Read hook payload from stdin
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .context("Failed to read stdin")?;

    let payload: HookPayload =
        serde_json::from_str(&input).unwrap_or_else(|_| HookPayload {
            hook_event_name: None,
            session_id: None,
            cwd: None,
            transcript_path: None,
            tool_name: None,
            tool_input: None,
            message: None,
        });

    let hook_event = payload.hook_event_name.as_deref().unwrap_or("");
    let session_id = payload.session_id.as_deref().unwrap_or("default");
    let transcript = payload.transcript_path.as_deref().unwrap_or("");

    // Derive project/worktree from CLI args or cwd
    let (project, worktree) = if let Some(p) = &cli_project {
        (p.clone(), cli_branch.clone().unwrap_or_default())
    } else {
        derive_project_worktree(payload.cwd.as_deref())
    };

    let task = cli_task.unwrap_or_default();

    // Get tmux context (inheriting $TMUX so tmux targets the right server)
    let tmux_ctx = get_tmux_context();

    // Build title
    let mut title = if !worktree.is_empty() {
        format!("Claude — {project}/{worktree}")
    } else {
        format!("Claude — {project}")
    };

    // Build subtitle from tmux location
    let subtitle = tmux_ctx
        .as_ref()
        .map(|ctx| format!("{} › {}", ctx.session, ctx.window));

    // Build message based on event type
    let (message, sound) = match hook_event {
        "Stop" | "SubagentStop" => {
            let excerpt = get_transcript_excerpt(transcript, 300);
            let msg = if !excerpt.is_empty() {
                let summary = get_haiku_summary(&excerpt);
                if !summary.is_empty() {
                    summary
                } else if excerpt.len() > 120 {
                    format!("{}...", &excerpt[..120])
                } else {
                    excerpt
                }
            } else {
                "Done".to_string()
            };
            (msg, "Blow")
        }
        "Notification" => {
            let msg = payload
                .message
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("Notification from Claude")
                .to_string();
            (msg, "Blow")
        }
        "PermissionRequest" => {
            title.push_str(" ⚠️");
            let msg = build_permission_message(
                payload.tool_name.as_deref(),
                payload.tool_input.as_ref(),
            );
            (msg, "Glass")
        }
        _ => (format!("Event: {hook_event}"), "Blow"),
    };

    // Build terminal-notifier args
    let mut notifier_args: Vec<String> = vec![
        "-title".into(),
        title,
        "-message".into(),
        message.clone(),
        "-sound".into(),
        sound.into(),
        "-group".into(),
        format!("claude-{session_id}"),
    ];

    if let Some(sub) = &subtitle {
        notifier_args.push("-subtitle".into());
        notifier_args.push(sub.clone());
    }

    // Click-to-switch tmux: use the socket name from $TMUX to target the right server
    if let Some(ctx) = &tmux_ctx {
        if !ctx.session.is_empty() && !ctx.window_index.is_empty() {
            let execute_cmd = if !ctx.socket_name.is_empty() {
                format!(
                    "tmux -L {} select-window -t '{}:{}' && tmux -L {} switch-client -t '{}'",
                    ctx.socket_name, ctx.session, ctx.window_index,
                    ctx.socket_name, ctx.session,
                )
            } else {
                format!(
                    "tmux select-window -t '{}:{}' && tmux switch-client -t '{}'",
                    ctx.session, ctx.window_index, ctx.session,
                )
            };
            notifier_args.push("-execute".into());
            notifier_args.push(execute_cmd);
        }
    }

    // Send macOS notification (fire and forget)
    let _ = Command::new("terminal-notifier")
        .args(&notifier_args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();

    // tmux integration: bell + display-message
    if let Some(ctx) = &tmux_ctx {
        if !ctx.session.is_empty() {
            // Ring bell to flag the window in tmux status bar
            print!("\x07");

            // Show message in tmux status line for 8 seconds
            let label = if !worktree.is_empty() {
                format!("{project}/{worktree}")
            } else {
                project.clone()
            };
            let display_msg = if !task.is_empty() {
                format!("[{label}/{task}] {message}")
            } else {
                format!("[{label}] {message}")
            };
            let mut tmux_cmd = Command::new("tmux");
            if !ctx.socket_name.is_empty() {
                tmux_cmd.args(["-L", &ctx.socket_name]);
            }
            if !ctx.pane_id.is_empty() {
                tmux_cmd.args(["display-message", "-d", "8000", "-t", &ctx.pane_id, &display_msg]);
            } else {
                tmux_cmd.args(["display-message", "-d", "8000", &display_msg]);
            }
            let _ = tmux_cmd.status();
        }
    }

    // Pipeline completion: if --phase is set and this is a Stop event,
    // read the output file and send task:completed to the opera server
    if let Some(phase) = &cli_phase {
        if hook_event == "Stop" || hook_event == "SubagentStop" {
            send_pipeline_completion(
                &project,
                &worktree,
                &task,
                phase,
                session_id,
                payload.cwd.as_deref(),
            );
        }
    }

    Ok(())
}

/// Read the .ndjson output file from the pipeline phase and send
/// a `task:completed` command to the opera server.
fn send_pipeline_completion(
    project: &str,
    branch: &str,
    task: &str,
    phase: &str,
    session_id: &str,
    cwd: Option<&str>,
) {
    // Derive the output file path from cwd + .opera/<task>-<phase>.ndjson
    let output_file = match cwd {
        Some(dir) => {
            let suffix = match phase {
                "plan" => "plan",
                "execute" => "exec",
                _ => phase,
            };
            format!("{dir}/.opera/{task}-{suffix}.ndjson")
        }
        None => {
            eprintln!("[notify] No cwd available, cannot locate output file");
            return;
        }
    };

    // Reject paths containing ".." to prevent path traversal
    if output_file.contains("..") {
        eprintln!("[notify] Suspicious path rejected: {output_file}");
        return;
    }

    // Check file size before reading (50 MB limit)
    const MAX_OUTPUT_SIZE: u64 = 50 * 1024 * 1024;
    match std::fs::metadata(&output_file) {
        Ok(m) if m.len() > MAX_OUTPUT_SIZE => {
            eprintln!(
                "[notify] Output file {} exceeds {} MB limit, skipping",
                output_file,
                MAX_OUTPUT_SIZE / (1024 * 1024),
            );
            send_completion_to_server(project, branch, task, phase, "", "unknown", Some("Output file too large"));
            return;
        }
        Err(e) => {
            eprintln!("[notify] Cannot stat output file {output_file}: {e}");
            send_completion_to_server(project, branch, task, phase, "", "unknown", Some(&format!("Cannot stat output: {e}")));
            return;
        }
        _ => {}
    }

    // Read and parse the output file
    let (output_text, file_session_id) = match std::fs::read_to_string(&output_file) {
        Ok(content) => crate::stream::parse_stream_output(&content),
        Err(e) => {
            eprintln!("[notify] Failed to read output file {output_file}: {e}");
            // Send a failure notification
            send_completion_to_server(project, branch, task, phase, "", session_id, Some(&format!("Failed to read output: {e}")));
            return;
        }
    };

    // Prefer session_id from the output file, fall back to hook stdin
    let final_session_id = file_session_id.as_deref().unwrap_or(session_id);

    if output_text.is_empty() {
        send_completion_to_server(project, branch, task, phase, "", final_session_id, Some("Claude produced no output"));
    } else {
        send_completion_to_server(project, branch, task, phase, &output_text, final_session_id, None);
    }
}

/// Send a task:completed command to the opera server socket.
fn send_completion_to_server(
    project: &str,
    branch: &str,
    task: &str,
    phase: &str,
    output: &str,
    session_id: &str,
    error: Option<&str>,
) {
    // Load config to find server socket path
    let config = match crate::config::load_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[notify] Failed to load config: {e}");
            return;
        }
    };

    let socket_path = crate::state::state_path(&config)
        .parent()
        .unwrap_or(std::path::Path::new("/tmp"))
        .join("opera.sock");

    let mut payload = serde_json::json!({
        "project": project,
        "branch": branch,
        "task": task,
        "phase": phase,
        "output": output,
        "sessionId": session_id,
    });

    if let Some(err) = error {
        payload["error"] = serde_json::json!(err);
    }

    let request = serde_json::json!({
        "command": "task:completed",
        "payload": payload,
    });

    // Use a blocking socket write (we're in sync code)
    match std::os::unix::net::UnixStream::connect(&socket_path) {
        Ok(mut stream) => {
            use std::io::Write;
            let mut line = serde_json::to_string(&request).unwrap_or_default();
            line.push('\n');
            if let Err(e) = stream.write_all(line.as_bytes()) {
                eprintln!("[notify] Failed to write to opera server: {e}");
            }
            // Read response (best effort, don't block long)
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut buf = [0u8; 1024];
            let _ = std::io::Read::read(&mut stream, &mut buf);
        }
        Err(e) => {
            eprintln!("[notify] Failed to connect to opera server at {}: {e}", socket_path.display());
        }
    }
}

/// Derive project and worktree (branch) from cwd, matching notify.sh logic.
fn derive_project_worktree(cwd: Option<&str>) -> (String, String) {
    match cwd {
        Some(path) if !path.is_empty() => {
            let p = std::path::Path::new(path);
            let worktree = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let project = p
                .parent()
                .and_then(|pp| pp.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();

            let user = std::env::var("USER").unwrap_or_default();
            if project.is_empty() || project == "." || project == "/" || project == user {
                (worktree, String::new())
            } else {
                (project, worktree)
            }
        }
        _ => ("unknown".to_string(), String::new()),
    }
}

/// Get tmux context by querying the tmux server (inheriting $TMUX env).
fn get_tmux_context() -> Option<TmuxContext> {
    let tmux_env = std::env::var("TMUX").ok()?;
    if tmux_env.is_empty() {
        return None;
    }

    // Parse socket name from $TMUX: format is "/path/to/socket,pid,idx"
    let socket_name = tmux_env
        .split(',')
        .next()
        .and_then(|socket_path| {
            std::path::Path::new(socket_path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
        })
        .unwrap_or_default();

    let pane_id = std::env::var("TMUX_PANE").unwrap_or_default();

    // Query tmux for session/window info using the pane target
    let (session, window, window_index) = if !pane_id.is_empty() {
        (
            tmux_display(&socket_name, Some(&pane_id), "#S"),
            tmux_display(&socket_name, Some(&pane_id), "#W"),
            tmux_display(&socket_name, Some(&pane_id), "#I"),
        )
    } else {
        (
            tmux_display(&socket_name, None, "#S"),
            tmux_display(&socket_name, None, "#W"),
            tmux_display(&socket_name, None, "#I"),
        )
    };

    Some(TmuxContext {
        session,
        window,
        window_index,
        pane_id,
        socket_name,
    })
}

/// Run `tmux display-message` to query a format string.
fn tmux_display(socket_name: &str, pane_target: Option<&str>, format: &str) -> String {
    let mut cmd = Command::new("tmux");
    if !socket_name.is_empty() {
        cmd.args(["-L", socket_name]);
    }
    cmd.args(["display-message", "-p"]);
    if let Some(target) = pane_target {
        cmd.args(["-t", target]);
    }
    cmd.arg(format);

    cmd.output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Extract the last assistant message from a JSONL transcript file.
fn get_transcript_excerpt(transcript_path: &str, max_chars: usize) -> String {
    if transcript_path.is_empty() {
        return String::new();
    }
    let path = std::path::Path::new(transcript_path);
    if !path.exists() {
        return String::new();
    }

    // Read the file and take the last 100 lines
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return String::new(),
    };

    let lines: Vec<&str> = content.lines().collect();
    let start = if lines.len() > 100 { lines.len() - 100 } else { 0 };

    // Find the last assistant message
    let mut last_excerpt = String::new();
    for line in &lines[start..] {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(line) {
            if val.get("role").and_then(|r| r.as_str()) != Some("assistant") {
                continue;
            }
            // Try .message.content or .content
            let content_val = val
                .get("message")
                .and_then(|m| m.get("content"))
                .or_else(|| val.get("content"));

            if let Some(cv) = content_val {
                let text = match cv {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Array(arr) => {
                        arr.iter()
                            .filter_map(|item| {
                                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                                    item.get("text").and_then(|t| t.as_str()).map(|s| s.to_string())
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    }
                    _ => String::new(),
                };
                if !text.is_empty() {
                    last_excerpt = text;
                }
            }
        }
    }

    if last_excerpt.len() > max_chars {
        last_excerpt.truncate(max_chars);
    }
    last_excerpt
}

/// Get a Haiku summary of the transcript excerpt via the Anthropic API.
fn get_haiku_summary(raw_text: &str) -> String {
    // Check if summaries are disabled
    if std::env::var("CLAUDE_HOOK_HAIKU_SUMMARY").as_deref() == Ok("false") {
        return String::new();
    }

    // Find API key
    let api_key = std::env::var("ANTHROPIC_API_KEY").ok().or_else(|| {
        let key_path = dirs::home_dir()?.join(".config/anthropic/api_key");
        std::fs::read_to_string(key_path).ok().map(|s| s.trim().to_string())
    });

    let api_key = match api_key {
        Some(k) if !k.is_empty() => k,
        _ => return String::new(),
    };

    if raw_text.is_empty() {
        return String::new();
    }

    let truncated = if raw_text.len() > 500 {
        &raw_text[..500]
    } else {
        raw_text
    };

    let prompt = format!(
        "Summarize what Claude just did in one short sentence (max 80 chars) for a macOS notification. Be specific about the action. Raw text: {truncated}"
    );

    let body = serde_json::json!({
        "model": "claude-haiku-4-5-20241022",
        "max_tokens": 60,
        "messages": [{"role": "user", "content": prompt}]
    });

    let output = Command::new("curl")
        .args([
            "-s",
            "--max-time", "5",
            "-H", &format!("x-api-key: {api_key}"),
            "-H", "anthropic-version: 2023-06-01",
            "-H", "content-type: application/json",
            "-d", &body.to_string(),
            "https://api.anthropic.com/v1/messages",
        ])
        .output()
        .ok();

    let output = match output {
        Some(o) if o.status.success() => o,
        _ => return String::new(),
    };

    let response: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(v) => v,
        Err(_) => return String::new(),
    };

    response
        .get("content")
        .and_then(|c| c.get(0))
        .and_then(|item| item.get("text"))
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}

/// Build the notification message for PermissionRequest events.
fn build_permission_message(
    tool_name: Option<&str>,
    tool_input: Option<&serde_json::Value>,
) -> String {
    let Some(name) = tool_name else {
        return "Permission requested".to_string();
    };

    let detail = tool_input
        .filter(|v| !v.is_null())
        .and_then(|input| {
            match name {
                "Bash" => input.get("command").and_then(|v| v.as_str()),
                "Read" | "Write" | "Edit" | "Glob" => input
                    .get("file_path")
                    .or_else(|| input.get("pattern"))
                    .and_then(|v| v.as_str()),
                "Grep" => input.get("pattern").and_then(|v| v.as_str()),
                "Task" => input.get("description").and_then(|v| v.as_str()),
                "WebFetch" => input.get("url").and_then(|v| v.as_str()),
                _ => None,
            }
        });

    match detail {
        Some(d) => {
            let truncated = if d.len() > 80 { &d[..80] } else { d };
            format!("{name}: {truncated}")
        }
        None => format!("Permission: {name}"),
    }
}
