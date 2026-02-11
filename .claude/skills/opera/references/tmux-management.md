# tmux Management

Opera uses tmux for terminal multiplexing with a per-project socket isolation model.

## Hierarchy

```
tmux socket (per project)  →  tmux -L opera-<project>
├── session (per branch)   →  session name = branch name
│   ├── window (user-configured)  →  editor, dev-server, tests, etc.
│   └── window (per task)  →  window name = task name (Claude Code runs here)
```

## Why Per-Project Sockets

Each project gets its own tmux socket (`tmux -L opera-<project>`) rather than sharing one
global socket. Benefits:

- **Isolation**: Kill an entire project's tmux environment cleanly with `tmux -L opera-<project> kill-server`
- **No name collisions**: Different projects can have branches/sessions with the same name
- **Independent lifecycle**: Starting/stopping one project doesn't affect others
- **Clean `tmux ls`**: Each socket's `tmux ls` shows only that project's sessions

## Rust Command Templates

All tmux operations use `std::process::Command`. The helper:

```rust
use std::process::Command;

fn tmux(project: &str) -> Command {
    let mut cmd = Command::new("tmux");
    cmd.arg("-L").arg(format!("opera-{}", project));
    cmd
}
```

### Create Project Socket + Main Session

```rust
fn create_project_socket(project: &str, root_dir: &Path, windows: &[String]) -> Result<()> {
    // Create the first session (main branch) — this also creates the socket
    tmux(project)
        .args(["new-session", "-d", "-s", "main", "-c"])
        .arg(root_dir)
        .status()?;

    // Create configured windows
    for window in windows {
        tmux(project)
            .args(["new-window", "-t", "main", "-n", window, "-c"])
            .arg(root_dir)
            .status()?;
    }

    // Kill the default window (window 0, created automatically by new-session)
    // Only if we created at least one named window
    if !windows.is_empty() {
        tmux(project)
            .args(["kill-window", "-t", "main:0"])
            .status()?;
    }

    Ok(())
}
```

### Create Branch Session

```rust
fn create_branch_session(
    project: &str,
    branch: &str,
    worktree_path: &Path,
    windows: &[String],
) -> Result<()> {
    // Create session for the branch
    tmux(project)
        .args(["new-session", "-d", "-s", branch, "-c"])
        .arg(worktree_path)
        .status()?;

    // Create configured windows
    for window in windows {
        tmux(project)
            .args(["new-window", "-t", branch, "-n", window, "-c"])
            .arg(worktree_path)
            .status()?;
    }

    // Kill the default window
    if !windows.is_empty() {
        tmux(project)
            .args(["kill-window", "-t", &format!("{}:0", branch)])
            .status()?;
    }

    Ok(())
}
```

### Create Task Window

```rust
fn create_task_window(
    project: &str,
    branch: &str,
    task: &str,
    worktree_path: &Path,
) -> Result<()> {
    tmux(project)
        .args(["new-window", "-t", branch, "-n", task, "-c"])
        .arg(worktree_path)
        .status()?;
    Ok(())
}
```

### Attach to Project Socket

```rust
fn attach_to_project(project: &str) -> Result<()> {
    tmux(project)
        .args(["attach"])
        .status()?;
    Ok(())
}
```

### Switch to Branch Session

```rust
fn switch_to_session(project: &str, branch: &str) -> Result<()> {
    tmux(project)
        .args(["switch-client", "-t", branch])
        .status()?;
    Ok(())
}
```

### Send Keys to Window (for Claude spawning)

```rust
fn send_keys(project: &str, target: &str, keys: &str) -> Result<()> {
    tmux(project)
        .args(["send-keys", "-t", target, keys, "Enter"])
        .status()?;
    Ok(())
}
```

Target format: `<session>:<window>` e.g., `auth-refactor:fix-login`.

### Kill Task Window

```rust
fn kill_window(project: &str, branch: &str, task: &str) -> Result<()> {
    tmux(project)
        .args(["kill-window", "-t", &format!("{}:{}", branch, task)])
        .status()?;
    Ok(())
}
```

### Kill Branch Session

```rust
fn kill_session(project: &str, branch: &str) -> Result<()> {
    tmux(project)
        .args(["kill-session", "-t", branch])
        .status()?;
    Ok(())
}
```

### Kill Project Socket

```rust
fn kill_project(project: &str) -> Result<()> {
    tmux(project)
        .args(["kill-server"])
        .status()?;
    Ok(())
}
```

## Detection

### Check if Socket Exists

```rust
fn socket_exists(project: &str) -> bool {
    tmux(project)
        .args(["list-sessions", "-F", "#{session_name}"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
```

### Check if Session Exists

```rust
fn session_exists(project: &str, session: &str) -> bool {
    tmux(project)
        .args(["has-session", "-t", session])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
```

### List Sessions

```rust
fn list_sessions(project: &str) -> Result<Vec<String>> {
    let output = tmux(project)
        .args(["list-sessions", "-F", "#{session_name}"])
        .output()?;
    let sessions = String::from_utf8(output.stdout)?
        .lines()
        .map(String::from)
        .collect();
    Ok(sessions)
}
```

### List Windows in Session

```rust
fn list_windows(project: &str, session: &str) -> Result<Vec<String>> {
    let output = tmux(project)
        .args(["list-windows", "-t", session, "-F", "#{window_name}"])
        .output()?;
    let windows = String::from_utf8(output.stdout)?
        .lines()
        .map(String::from)
        .collect();
    Ok(windows)
}
```

## Cleanup Patterns

### Remove Task
1. Kill the task's tmux window
2. Remove task from state

### Remove Branch
1. Kill all task windows in the branch session
2. Kill the branch tmux session
3. Remove git worktree (see git-worktree.md)
4. Remove branch from state

### Remove Project
1. Kill the entire tmux socket (`kill-server`)
2. Remove all worktrees except main
3. Remove project from state

## AFK Snapshot

Before entering AFK mode, snapshot the tmux state:

```rust
fn snapshot_tmux(project: &str) -> Result<TmuxSessionSnapshot> {
    let sessions = list_sessions(project)?;
    let mut active_windows = HashMap::new();

    for session in &sessions {
        // Get active window for each session
        let output = tmux(project)
            .args(["display-message", "-t", session, "-p", "#{window_name}"])
            .output()?;
        let active = String::from_utf8(output.stdout)?.trim().to_string();
        active_windows.insert(session.clone(), active);
    }

    Ok(TmuxSessionSnapshot {
        project: project.to_string(),
        socket: format!("opera-{}", project),
        sessions,
        active_windows,
    })
}
```

### ATK Restore

On returning from AFK:
1. For each project in snapshot, verify tmux socket still exists
2. For sessions that were killed during AFK, recreate them
3. Restore active window selection per session
4. Detach any executor-only sessions created during AFK
