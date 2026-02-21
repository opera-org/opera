use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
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

/// Create a git worktree for the given branch.
/// Tries creating a new branch first; falls back to checking out an existing branch.
pub fn create_worktree(repo_root: &str, branch: &str, target_dir: &str) -> Result<PathBuf> {
    // Try creating a new branch with the worktree
    let output = Command::new("git")
        .args(["-C", repo_root, "worktree", "add", "-b", branch, target_dir])
        .output()
        .context("Failed to run git worktree add")?;

    if output.status.success() {
        return Ok(PathBuf::from(target_dir));
    }

    // Fallback: branch already exists, just check it out into the worktree
    let output = Command::new("git")
        .args(["-C", repo_root, "worktree", "add", target_dir, branch])
        .output()
        .context("Failed to run git worktree add (existing branch)")?;

    if output.status.success() {
        return Ok(PathBuf::from(target_dir));
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    anyhow::bail!("git worktree add failed: {stderr}")
}

/// Copy env files from source worktree to target worktree.
/// Silently skips files that don't exist in source.
pub fn copy_env_files(source: &str, target: &str, env_files: &[String]) -> Result<()> {
    let source = Path::new(source);
    let target = Path::new(target);

    for pattern in env_files {
        let src_file = source.join(pattern);
        if !src_file.exists() {
            continue;
        }
        let dst_file = target.join(pattern);
        if let Some(parent) = dst_file.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create dir {}", parent.display()))?;
        }
        std::fs::copy(&src_file, &dst_file)
            .with_context(|| format!("Failed to copy {} to {}", src_file.display(), dst_file.display()))?;
    }

    Ok(())
}

/// Remove a git worktree. If `force` is true, uses `--force` flag.
pub fn remove_worktree(repo_root: &str, worktree_path: &str, force: bool) -> Result<()> {
    let mut args = vec!["-C", repo_root, "worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(worktree_path);

    let output = Command::new("git")
        .args(&args)
        .output()
        .context("Failed to run git worktree remove")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git worktree remove failed: {stderr}");
    }

    Ok(())
}

/// Delete a local git branch. Uses `-d` by default, `-D` if `force` is true.
pub fn delete_branch(repo_root: &str, branch: &str, force: bool) -> Result<()> {
    let flag = if force { "-D" } else { "-d" };
    let output = Command::new("git")
        .args(["-C", repo_root, "branch", flag, branch])
        .output()
        .context("Failed to run git branch delete")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git branch {flag} failed: {stderr}");
    }

    Ok(())
}

/// List branches that have been merged into `target_branch`.
/// Returns branch names excluding the target branch itself.
pub fn list_merged_branches(repo_root: &str, target_branch: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["-C", repo_root, "branch", "--merged", target_branch])
        .output()
        .context("Failed to run git branch --merged")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git branch --merged failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let branches = stdout
        .lines()
        .map(|line| line.trim().trim_start_matches("* ").to_string())
        .filter(|name| !name.is_empty() && name != target_branch)
        .collect();

    Ok(branches)
}

/// Check if a worktree has uncommitted changes.
pub fn is_worktree_dirty(worktree_path: &str) -> Result<bool> {
    let output = Command::new("git")
        .args(["-C", worktree_path, "status", "--porcelain"])
        .output()
        .context("Failed to run git status")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("git status failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(!stdout.trim().is_empty())
}
