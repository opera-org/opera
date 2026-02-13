use anyhow::Result;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
    pub is_bare: bool,
}

pub fn create_worktree(_repo_root: &str, _branch: &str, _target_dir: &str) -> Result<PathBuf> {
    todo!("git worktree add for new branch")
}

pub fn copy_env_files(_source: &str, _target: &str, _env_files: &[String]) -> Result<()> {
    todo!("Copy .env files from main worktree to new worktree")
}

pub fn list_worktrees(_repo_root: &str) -> Result<Vec<WorktreeInfo>> {
    todo!("git worktree list --porcelain")
}

pub fn remove_worktree(_repo_root: &str, _worktree_path: &str) -> Result<()> {
    todo!("git worktree remove")
}

pub fn is_worktree_dirty(_worktree_path: &str) -> Result<bool> {
    todo!("git status --porcelain to check for uncommitted changes")
}
