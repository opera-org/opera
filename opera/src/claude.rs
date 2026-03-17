use anyhow::{Context, Result};
use shell_escape::escape;
use std::borrow::Cow;
use std::path::Path;

use crate::tmux;

pub fn spawn_claude(
    project: &str,
    branch: &str,
    session: &str,
    window: &str,
    worktree_path: &str,
    task_name: &str,
    skip_permissions: bool,
) -> Result<()> {
    // Write hooks config first so Claude picks it up on start
    write_hooks_config(worktree_path, project, branch, task_name)?;

    // Spawn claude via send-keys
    let claude_cmd = if skip_permissions {
        "claude --dangerously-skip-permissions"
    } else {
        "claude"
    };
    tmux::send_keys(project, session, window, claude_cmd)?;

    Ok(())
}

/// Spawn Claude in headless (-p) mode with stream-json output to a file.
/// Used by the TG bot pipeline for plan/execute phases.
pub fn spawn_claude_headless(
    project: &str,
    branch: &str,
    session: &str,
    window: &str,
    worktree_path: &str,
    task_name: &str,
    phase: &str,
    prompt_file: &str,
    output_file: &str,
    resume_session_id: Option<&str>,
    skip_permissions: bool,
    allowed_tools: Option<&str>,
    system_prompt: Option<&str>,
) -> Result<()> {
    // Write hooks config with --phase arg so notify knows how to handle completion
    write_hooks_config_with_phase(worktree_path, project, branch, task_name, phase)?;

    // Ensure .opera dir exists for prompt/output files
    let opera_dir = Path::new(worktree_path).join(".opera");
    std::fs::create_dir_all(&opera_dir)
        .with_context(|| format!("Failed to create .opera dir at {}", opera_dir.display()))?;

    // Ensure .opera/ and .claude/hooks.json are gitignored
    ensure_gitignore(worktree_path)?;

    // Build the claude -p command and write it to a script file.
    // We use a script file because the command can be very long (system prompts, paths)
    // and tmux send-keys has issues with long strings (wrapping, double execution).
    let mut args: Vec<String> = vec![
        format!("-p \"$(cat {})\"", escape(Cow::Borrowed(prompt_file))),
        "--output-format stream-json".to_string(),
        "--verbose".to_string(),
    ];

    if let Some(session_id) = resume_session_id {
        args.push(format!("--resume {}", escape(Cow::Borrowed(session_id))));
    }

    if skip_permissions {
        args.push("--dangerously-skip-permissions".to_string());
    } else if let Some(tools) = allowed_tools {
        args.push(format!("--allowedTools {}", escape(Cow::Borrowed(tools))));
    }

    if let Some(sp) = system_prompt {
        args.push(format!("--append-system-prompt {}", escape(Cow::Borrowed(sp))));
    }

    // Build the notify command that runs AFTER Claude exits.
    // Hooks don't fire in -p mode, so we chain the completion notification
    // into the script itself.
    let notify_cmd = format!(
        "opera notify --project {} --branch {} --task {} --phase {}",
        escape(Cow::Borrowed(project)),
        escape(Cow::Borrowed(branch)),
        escape(Cow::Borrowed(task_name)),
        escape(Cow::Borrowed(phase)),
    );

    // The script: run Claude with output to file, then send completion via opera notify.
    // We pipe a synthetic hook payload (with session_id from the output) to opera notify.
    let cmd_parts: Vec<String> = vec![
        "#!/bin/sh".to_string(),
        format!("claude {} \\\n  > {} 2>&1",
            args.join(" \\\n  "),
            escape(Cow::Borrowed(output_file)),
        ),
        String::new(),
        "# Extract session_id from the result line of the output".to_string(),
        format!(
            "SESSION_ID=$(grep '\"type\":\"result\"' {} | head -1 | sed 's/.*\"session_id\":\"\\([^\"]*\\)\".*/\\1/')",
            escape(Cow::Borrowed(output_file)),
        ),
        format!(
            "echo '{{\"hook_event_name\":\"Stop\",\"session_id\":\"'\"$SESSION_ID\"'\",\"cwd\":\"{}\"}}' | {}",
            worktree_path.replace('\'', "'\\''"),
            notify_cmd,
        ),
    ];

    let script_content = cmd_parts.join("\n");
    let script_path = opera_dir.join(format!("{task_name}-run.sh"));
    std::fs::write(&script_path, &script_content)
        .with_context(|| format!("Failed to write run script to {}", script_path.display()))?;

    // Make executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&script_path, perms)?;
    }

    let run_cmd = format!("bash {}", script_path.to_string_lossy());
    tmux::send_keys(project, session, window, &run_cmd)?;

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
    write_hooks_config_inner(worktree_path, project, branch, task, None)
}

pub fn write_hooks_config_with_phase(
    worktree_path: &str,
    project: &str,
    branch: &str,
    task: &str,
    phase: &str,
) -> Result<()> {
    write_hooks_config_inner(worktree_path, project, branch, task, Some(phase))
}

fn write_hooks_config_inner(
    worktree_path: &str,
    project: &str,
    branch: &str,
    task: &str,
    phase: Option<&str>,
) -> Result<()> {
    let hooks_dir = Path::new(worktree_path).join(".claude");
    std::fs::create_dir_all(&hooks_dir)
        .with_context(|| format!("Failed to create .claude dir at {}", hooks_dir.display()))?;

    let mut hook_command = format!(
        "opera notify --project {} --branch {} --task {}",
        escape(Cow::Borrowed(project)),
        escape(Cow::Borrowed(branch)),
        escape(Cow::Borrowed(task)),
    );
    if let Some(phase) = phase {
        hook_command.push_str(&format!(" --phase {}", escape(Cow::Borrowed(phase))));
    }

    let hook_entry = serde_json::json!([{
        "matcher": "",
        "hooks": [{
            "type": "command",
            "command": hook_command
        }]
    }]);

    let hooks_config = serde_json::json!({
        "hooks": {
            "Stop": hook_entry,
            "Notification": hook_entry,
            "SubagentStop": hook_entry,
        }
    });

    let hooks_path = hooks_dir.join("hooks.json");
    let content = serde_json::to_string_pretty(&hooks_config)
        .context("Failed to serialize hooks config")?;
    std::fs::write(&hooks_path, content)
        .with_context(|| format!("Failed to write hooks config to {}", hooks_path.display()))?;

    Ok(())
}

/// Ensure .opera/ and .claude/hooks.json are in the worktree's .gitignore.
fn ensure_gitignore(worktree_path: &str) -> Result<()> {
    let gitignore_path = Path::new(worktree_path).join(".gitignore");
    let existing = std::fs::read_to_string(&gitignore_path).unwrap_or_default();

    let mut additions = Vec::new();
    if !existing.lines().any(|l| l.trim() == ".opera/" || l.trim() == ".opera") {
        additions.push(".opera/");
    }
    if !existing.lines().any(|l| l.trim() == ".claude/hooks.json") {
        additions.push(".claude/hooks.json");
    }

    if !additions.is_empty() {
        let mut content = existing;
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        for entry in additions {
            content.push_str(entry);
            content.push('\n');
        }
        std::fs::write(&gitignore_path, content)
            .with_context(|| format!("Failed to write .gitignore at {}", gitignore_path.display()))?;
    }

    Ok(())
}
