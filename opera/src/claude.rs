use anyhow::Result;

pub fn spawn_claude(
    _project: &str,
    _session: &str,
    _window: &str,
    _worktree_path: &str,
    _task_name: &str,
    _auto_mode: bool,
) -> Result<()> {
    todo!("Build and send-keys a claude code command into the task tmux window")
}

pub fn stop_claude(_project: &str, _session: &str, _window: &str) -> Result<()> {
    todo!("Send SIGINT (C-c) to the claude process in the tmux window")
}

pub fn write_hooks_config(_worktree_path: &str, _task_name: &str) -> Result<()> {
    todo!("Write .claude/settings.json with hooks for task notifications")
}
