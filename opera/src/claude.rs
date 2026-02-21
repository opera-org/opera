use anyhow::{Context, Result};
use std::path::Path;

use crate::tmux;

pub fn spawn_claude(
    project: &str,
    session: &str,
    window: &str,
    worktree_path: &str,
    task_name: &str,
    _auto_mode: bool,
) -> Result<()> {
    // Write hooks config first so Claude picks it up on start
    write_hooks_config(worktree_path, project, session, task_name)?;

    // Spawn claude via send-keys
    let claude_cmd = "claude --dangerously-skip-permissions";
    tmux::send_keys(project, session, window, claude_cmd)?;

    Ok(())
}

pub fn stop_claude(project: &str, session: &str, window: &str) -> Result<()> {
    // Send Ctrl-C (no Enter) to stop Claude
    let target = format!("{session}:{window}");
    let status = tmux::tmux(project)
        .args(["send-keys", "-t", &target, "C-c", ""])
        .status()
        .context("Failed to send C-c to tmux window")?;
    if !status.success() {
        anyhow::bail!("Failed to send C-c to '{target}'");
    }
    Ok(())
}

pub fn write_hooks_config(
    worktree_path: &str,
    project: &str,
    branch: &str,
    task: &str,
) -> Result<()> {
    let hooks_dir = Path::new(worktree_path).join(".claude");
    std::fs::create_dir_all(&hooks_dir)
        .with_context(|| format!("Failed to create .claude dir at {}", hooks_dir.display()))?;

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
    let content = serde_json::to_string_pretty(&hooks_config)
        .context("Failed to serialize hooks config")?;
    std::fs::write(&hooks_path, content)
        .with_context(|| format!("Failed to write hooks config to {}", hooks_path.display()))?;

    Ok(())
}
