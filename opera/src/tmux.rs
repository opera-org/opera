use anyhow::Result;
use std::process::Command;

/// Build a `tmux` command targeting the per-project socket (`-L opera-<project>`).
pub fn tmux(project: &str) -> Command {
    let mut cmd = Command::new("tmux");
    cmd.arg("-L").arg(format!("opera-{project}"));
    cmd
}

/// Check if a tmux socket file exists for the given project.
pub fn socket_exists(project: &str) -> bool {
    // tmux sockets live in TMUX_TMPDIR or /tmp
    let tmpdir = std::env::var("TMUX_TMPDIR")
        .unwrap_or_else(|_| "/tmp".to_string());
    let socket_path = std::path::Path::new(&tmpdir).join(format!("opera-{project}"));
    socket_path.exists()
}

/// Check if a tmux session exists within a project socket.
pub fn session_exists(project: &str, session: &str) -> bool {
    tmux(project)
        .args(["has-session", "-t", session])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn create_project_socket(_project: &str) -> Result<()> {
    todo!("Create initial tmux server with project socket name")
}

pub fn create_branch_session(_project: &str, _session: &str, _dir: &str, _windows: &[String]) -> Result<()> {
    todo!("Create tmux session for branch with configured windows")
}

pub fn create_task_window(_project: &str, _session: &str, _window: &str, _dir: &str) -> Result<()> {
    todo!("Create a new tmux window in the branch session for a task")
}

pub fn attach_to_project(_project: &str) -> Result<()> {
    todo!("Attach to the project's tmux socket (new terminal context)")
}

pub fn switch_to_session(_project: &str, _session: &str) -> Result<()> {
    todo!("Switch the current tmux client to a different session")
}

pub fn send_keys(_project: &str, _session: &str, _window: &str, _keys: &str) -> Result<()> {
    todo!("Send keystrokes to a specific tmux window")
}

pub fn kill_window(_project: &str, _session: &str, _window: &str) -> Result<()> {
    todo!("Kill a specific tmux window")
}

pub fn kill_session(_project: &str, _session: &str) -> Result<()> {
    todo!("Kill an entire tmux session")
}

pub fn kill_project(_project: &str) -> Result<()> {
    todo!("Kill all sessions and the tmux server for a project")
}

pub fn list_sessions(_project: &str) -> Result<Vec<String>> {
    todo!("List all tmux sessions for a project socket")
}

pub fn list_windows(_project: &str, _session: &str) -> Result<Vec<String>> {
    todo!("List all windows in a tmux session")
}

pub fn snapshot_tmux(_project: &str) -> Result<Vec<crate::state::TmuxSessionSnapshot>> {
    todo!("Snapshot all sessions and windows for AFK mode")
}
