use anyhow::{Context, Result};
use std::process::Command;

use crate::config::WindowEntry;

/// Build a `tmux` command targeting the per-project socket (`-L opera-<project>`).
///
/// Clears `TMUX` and `TMUX_SOCKET` so the new `-L` server starts with a clean
/// environment. Without this, inheriting these vars from the parent shell causes
/// gpakosz/.tmux (and similar configs) to send theme/option commands to the
/// *original* tmux server instead of the opera `-L` server.
///
/// Also clears direnv's internal bookkeeping (`DIRENV_*`). The long-running
/// `opera-server` captures the env it was started with, so panes it spawns
/// would otherwise inherit the daemon's direnv state — notably a `DIRENV_DIR`
/// pointing at whatever directory the daemon was launched from. Scrubbing these
/// (like `TMUX`/`TMUX_SOCKET` above) lets each pane's shell re-evaluate direnv
/// from a clean slate against its own cwd, so per-directory context resolves by
/// location rather than by the daemon's startup directory. `CONTEXT` and
/// `CLAUDE_CONFIG_DIR` are deliberately left intact as a baseline that direnv
/// then overrides per directory.
pub fn tmux(project: &str) -> Command {
    let mut cmd = Command::new("tmux");
    cmd.env_remove("TMUX");
    cmd.env_remove("TMUX_SOCKET");
    cmd.env_remove("DIRENV_DIR");
    cmd.env_remove("DIRENV_DIFF");
    cmd.env_remove("DIRENV_FILE");
    cmd.env_remove("DIRENV_WATCHES");
    cmd.arg("-L").arg(format!("opera-{project}"));
    cmd
}

/// Build the tmux session name for a branch: `<project>/<branch>`.
pub fn session_name(project: &str, branch: &str) -> String {
    format!("{project}/{branch}")
}

/// Check if a tmux socket file exists for the given project.
pub fn socket_exists(project: &str) -> bool {
    tmux(project)
        .args(["list-sessions"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check if a tmux session exists within a project socket.
pub fn session_exists(project: &str, session: &str) -> bool {
    tmux(project)
        .args(["has-session", "-t", session])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Create a tmux session for a branch with configured windows.
/// If this is the first session, it also starts the tmux server for the project socket.
pub fn create_branch_session(project: &str, session: &str, dir: &str, windows: &[WindowEntry]) -> Result<()> {
    if windows.is_empty() {
        // No configured windows — just create the session with a default shell
        let status = tmux(project)
            .args(["new-session", "-d", "-s", session, "-c", dir])
            .status()
            .context("Failed to run tmux new-session")?;
        if !status.success() {
            anyhow::bail!("tmux new-session failed for session '{session}'");
        }
        return Ok(());
    }

    let first = &windows[0];
    // Create the session with the first window named
    let status = tmux(project)
        .args(["new-session", "-d", "-s", session, "-n", first.name(), "-c", dir])
        .status()
        .context("Failed to run tmux new-session")?;
    if !status.success() {
        anyhow::bail!("tmux new-session failed for session '{session}'");
    }

    // Send command for first window if configured
    if let Some(cmd) = first.command() {
        send_keys(project, session, first.name(), cmd)?;
    }

    // Create remaining configured windows
    for window in &windows[1..] {
        let name = window.name();
        let s = tmux(project)
            .args(["new-window", "-t", session, "-n", name, "-c", dir])
            .status()
            .context("Failed to run tmux new-window")?;
        if !s.success() {
            anyhow::bail!("tmux new-window failed for window '{name}' in session '{session}'");
        }

        if let Some(cmd) = window.command() {
            send_keys(project, session, name, cmd)?;
        }
    }

    Ok(())
}

pub fn create_task_window(project: &str, session: &str, window: &str, dir: &str) -> Result<()> {
    let status = tmux(project)
        .args(["new-window", "-t", session, "-n", window, "-c", dir])
        .status()
        .context("Failed to run tmux new-window")?;
    if !status.success() {
        anyhow::bail!("tmux new-window failed for window '{window}' in session '{session}'");
    }
    Ok(())
}

pub fn send_keys(project: &str, session: &str, window: &str, keys: &str) -> Result<()> {
    let target = format!("{session}:{window}");
    let status = tmux(project)
        .args(["send-keys", "-t", &target, keys, "Enter"])
        .status()
        .context("Failed to run tmux send-keys")?;
    if !status.success() {
        anyhow::bail!("tmux send-keys failed for target '{target}'");
    }
    Ok(())
}

pub fn kill_window(project: &str, session: &str, window: &str) -> Result<()> {
    let target = format!("{session}:{window}");
    let output = tmux(project)
        .args(["kill-window", "-t", &target])
        .output()
        .context("Failed to run tmux kill-window")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.contains("not found") {
            anyhow::bail!("tmux kill-window failed: {stderr}");
        }
    }
    Ok(())
}

/// Kill a tmux session. Idempotent — treats "session not found" as success.
pub fn kill_session(project: &str, session: &str) -> Result<()> {
    let output = tmux(project)
        .args(["kill-session", "-t", session])
        .output()
        .context("Failed to run tmux kill-session")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Treat "session not found" as success (idempotent)
        if !stderr.contains("session not found") {
            anyhow::bail!("tmux kill-session failed: {stderr}");
        }
    }

    Ok(())
}

pub fn kill_project(project: &str) -> Result<()> {
    let output = tmux(project)
        .args(["kill-server"])
        .output()
        .context("Failed to run tmux kill-server")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Treat "no server running" as success (idempotent)
        if !stderr.contains("no server running") && !stderr.contains("error connecting") {
            anyhow::bail!("tmux kill-server failed: {stderr}");
        }
    }
    Ok(())
}
pub fn list_sessions(project: &str) -> Result<Vec<String>> {
    let output = tmux(project)
        .args(["list-sessions", "-F", "#{session_name}"])
        .output()
        .context("Failed to run tmux list-sessions")?;
    if !output.status.success() {
        return Ok(vec![]);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.lines().map(|s| s.to_string()).collect())
}

pub fn list_windows(project: &str, session: &str) -> Result<Vec<String>> {
    let output = tmux(project)
        .args(["list-windows", "-t", session, "-F", "#{window_name}"])
        .output()
        .context("Failed to run tmux list-windows")?;
    if !output.status.success() {
        return Ok(vec![]);
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.lines().map(|s| s.to_string()).collect())
}

pub fn snapshot_tmux(_project: &str) -> Result<Vec<crate::state::TmuxSessionSnapshot>> {
    todo!("Snapshot all sessions and windows for AFK mode")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tmux()` must scrub the env vars that otherwise leak from the long-lived
    /// `opera-server` into every spawned pane: `TMUX`/`TMUX_SOCKET` (which would
    /// steer commands at the wrong tmux server) and `DIRENV_*` (the daemon's
    /// captured direnv bookkeeping, so panes re-resolve direnv by their own
    /// cwd). `env_remove` records each as an explicit removal, which surfaces in
    /// `get_envs()` as a `(key, None)` entry.
    #[test]
    fn tmux_scrubs_inherited_env() {
        let cmd = tmux("demo");
        let removed: Vec<String> = cmd
            .get_envs()
            .filter(|(_, val)| val.is_none())
            .map(|(key, _)| key.to_string_lossy().into_owned())
            .collect();

        for var in [
            "TMUX",
            "TMUX_SOCKET",
            "DIRENV_DIR",
            "DIRENV_DIFF",
            "DIRENV_FILE",
            "DIRENV_WATCHES",
        ] {
            assert!(
                removed.contains(&var.to_string()),
                "tmux() must scrub {var}; removed={removed:?}"
            );
        }
    }
}
