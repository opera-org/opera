use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
}

/// List all git worktrees for the repo at `repo_root`.
pub fn list_worktrees(repo_root: &str) -> Result<Vec<WorktreeInfo>> {
    let output = Command::new("git")
        .args(["-C", repo_root, "worktree", "list", "--porcelain"])
        .output()
        .context("Failed to run git worktree list")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git worktree list failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut worktrees = Vec::new();
    let mut current_path: Option<PathBuf> = None;

    for line in stdout.lines() {
        if let Some(path_str) = line.strip_prefix("worktree ") {
            current_path = Some(PathBuf::from(path_str));
        } else if let Some(branch_ref) = line.strip_prefix("branch ") {
            // branch line looks like "branch refs/heads/main"
            let branch_name = branch_ref
                .strip_prefix("refs/heads/")
                .unwrap_or(branch_ref);
            if let Some(path) = current_path.take() {
                worktrees.push(WorktreeInfo {
                    path,
                    branch: branch_name.to_string(),
                });
            }
        } else if line.is_empty() {
            current_path = None;
        }
    }

    Ok(worktrees)
}

pub fn create_worktree(_repo_root: &str, _branch: &str, _target_dir: &str) -> Result<PathBuf> {
    todo!("git worktree add for new branch")
}

pub fn copy_env_files(_source: &str, _target: &str, _env_files: &[String]) -> Result<()> {
    todo!("Copy .env files from main worktree to new worktree")
}

pub fn remove_worktree(_repo_root: &str, _worktree_path: &str) -> Result<()> {
    todo!("git worktree remove")
}

pub fn is_worktree_dirty(_worktree_path: &str) -> Result<bool> {
    todo!("git status --porcelain to check for uncommitted changes")
}
