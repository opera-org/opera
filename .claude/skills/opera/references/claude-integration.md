# Claude Code Integration

Opera spawns and manages Claude Code instances within tmux windows, using hooks for desktop
notifications and state tracking.

## Spawning Claude in tmux

Claude Code is spawned via `tmux send-keys` into a task window. The permissions mode is
configurable per project via `claudeMode` in `opera.json`:

- `"interactive"` (default) — runs `claude` normally, asks for permissions
- `"auto"` — runs `claude --dangerously-skip-permissions`

```rust
pub fn spawn_claude(
    project: &str,
    branch: &str,
    session: &str,
    window: &str,
    worktree_path: &str,
    task_name: &str,
    skip_permissions: bool,  // derived from project config's claude_mode
) -> Result<()> {
    write_hooks_config(worktree_path, project, branch, task_name)?;

    let claude_cmd = if skip_permissions {
        "claude --dangerously-skip-permissions"
    } else {
        "claude"
    };
    tmux::send_keys(project, session, window, claude_cmd)?;

    Ok(())
}
```

The `skip_permissions` flag is read from `ProjectConfig.claude_mode` in `handle_claude_spawn()`.

## Hooks Configuration

Opera writes a `.claude/hooks.json` file in each worktree to capture Claude events:

### Hook File Location

`<worktree_path>/.claude/hooks.json`

### Hook Events

Two events are captured:

1. **`Stop`** — Fires when Claude finishes a response. Used for completion notifications.
2. **`PostToolUse`** — Fires after each tool use. Used for progress tracking (optional).

### Generating Hooks Config

```rust
fn write_hooks_config(
    worktree_path: &Path,
    project: &str,
    branch: &str,
    task: &str,
) -> Result<()> {
    let hooks_dir = worktree_path.join(".claude");
    std::fs::create_dir_all(&hooks_dir)?;

    let hooks_config = serde_json::json!({
        "hooks": {
            "Stop": [{
                "matcher": "",
                "hooks": [{
                    "type": "command",
                    "command": format!(
                        "opera-hook-notify complete {} {} {}",
                        project, branch, task
                    )
                }]
            }]
        }
    });

    let hooks_path = hooks_dir.join("hooks.json");
    std::fs::write(&hooks_path, serde_json::to_string_pretty(&hooks_config)?)?;

    Ok(())
}
```

See [../assets/hooks.example.json](../assets/hooks.example.json) for the full template.

## Hook Notification Flow

```
Claude Code (in tmux)
    │ Stop event fires
    ▼
.claude/hooks.json runs command
    │ opera-hook-notify complete <project> <branch> <task>
    ▼
opera-hook-notify (shell script or Rust binary)
    │ Connects to Opera Server socket
    │ Sends: {"command":"notify:complete","payload":{"project":"...","branch":"...","task":"..."}}
    ▼
Opera Server
    │ Receives notification
    │ Updates task state
    │ Triggers desktop notification
    ▼
osascript (macOS)
    │ display notification "Task fix-login completed" with title "Opera: my-app"
    ▼
macOS Notification Center
```

## Desktop Notifications

On macOS, desktop notifications use `osascript`:

```rust
fn send_desktop_notification(title: &str, message: &str) -> Result<()> {
    Command::new("osascript")
        .args([
            "-e",
            &format!(
                "display notification \"{}\" with title \"{}\"",
                message.replace('"', "\\\""),
                title.replace('"', "\\\""),
            ),
        ])
        .status()?;
    Ok(())
}
```

Example notification:
- **Title**: `Opera: my-app`
- **Message**: `Task fix-login completed in branch auth-refactor`

## opera-hook-notify Script

This is a lightweight CLI that sends a socket message. It can be:

1. **A shell script** (simplest):
```bash
#!/bin/bash
# opera-hook-notify — installed at ~/.local/bin/opera-hook-notify
ACTION="$1"
PROJECT="$2"
BRANCH="$3"
TASK="$4"

SOCKET="${XDG_DATA_HOME:-$HOME/.local/share}/opera/opera-server.sock"

echo "{\"command\":\"notify:${ACTION}\",\"payload\":{\"project\":\"${PROJECT}\",\"branch\":\"${BRANCH}\",\"task\":\"${TASK}\"}}" | nc -U "$SOCKET"
```

2. **Part of the opera binary** (better — reuses socket client code):
```bash
opera hook-notify complete my-app auth-refactor fix-login
```

The second approach avoids depending on `nc` and shares the same socket client implementation.

## Plan vs Execute Mode

### Plan Mode
- Claude reads code and generates a plan
- No file modifications
- Output captured as plan text
- Used during initial task creation and AFK mode for non-executor sessions

### Execute Mode
- Claude makes code changes
- Used after plan approval
- Hooks fire on completion for notifications

### Mode Switching

When a plan is approved (via TG bot or locally), the Opera server:

1. Sends interrupt to the plan-mode Claude session (Ctrl+C via tmux send-keys)
2. Spawns a new Claude session in execute mode with the approved plan as context
3. Updates task state to reflect the mode change

```rust
fn switch_to_execute(project: &str, branch: &str, task: &str) -> Result<()> {
    let target = format!("{}:{}", branch, task);

    // Send Ctrl+C to stop current Claude session
    tmux(project)
        .args(["send-keys", "-t", &target, "C-c", ""])
        .status()?;

    // Brief pause for cleanup
    std::thread::sleep(std::time::Duration::from_millis(500));

    // Start Claude in execute mode
    let cmd = "claude --dangerously-skip-permissions";
    tmux(project)
        .args(["send-keys", "-t", &target, cmd, "Enter"])
        .status()?;

    Ok(())
}
```

## Session Tracking

The `TaskState` tracks Claude session IDs for both planner and executor:

```rust
pub struct TaskState {
    pub name: String,
    pub tmux_window: String,
    pub claude_session_id: Option<String>,
    pub mode: ClaudeMode,
}
```

Session IDs can be captured from Claude's output in the tmux pane if needed, or generated
by Opera and passed to Claude via environment variables.

## Replacing StubPipelineHandler

The existing `telegram-bot/src/pipeline/stub.ts` provides a mock implementation of the
`PipelineHandler` interface. The real integration replaces this with Opera Server commands:

| PipelineHandler method | Opera Server action |
|----------------------|-------------------|
| `onTaskCreated` | `claude:spawn` in plan mode |
| `onTaskApproved` | `claude:spawn` in execute mode (or mode switch) |
| `onTaskChangesRequested` | Send feedback to Claude via tmux send-keys |
| `onTaskFinalized("commit")` | Run `git commit` in worktree |
| `onTaskFinalized("push")` | Run `git push` in worktree |
| `onTaskCancelled` | `claude:stop` + cleanup |
| `onStage` | Run `git add` in worktree |
| `onDiff` | Run `git diff` in worktree |
| `onFiles` | Run `git status` in worktree |

This replacement happens gradually — the stub continues to work for development/testing while
the real pipeline is built.
