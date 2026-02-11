# Git Worktree Management

Opera uses git worktrees to provide isolated working directories per branch. Each branch gets
its own filesystem copy of the repo, allowing concurrent work without stashing or switching
branches.

## Directory Layout

```
~/.dev/                              # Parent directory
├── my-app/                          # rootDir — main branch (not a worktree, it's the main repo)
├── my-app-auth-refactor/            # worktree for auth-refactor branch
├── my-app-fix-payments/             # worktree for fix-payments branch
└── my-app-ui-redesign/              # worktree for ui-redesign branch
```

Pattern: `<parentDir>/<project>-<branch>/`

Where `<parentDir>` is the parent directory of `rootDir` (i.e., `rootDir/..`).

The main branch uses `rootDir` directly — it is the original git repository, not a worktree.

## Creating a Worktree

```rust
use std::path::{Path, PathBuf};
use std::process::Command;

fn create_worktree(
    root_dir: &Path,
    project: &str,
    branch: &str,
) -> Result<PathBuf> {
    let parent_dir = root_dir.parent()
        .ok_or_else(|| anyhow::anyhow!("rootDir has no parent"))?;
    let worktree_path = parent_dir.join(format!("{}-{}", project, branch));

    // Create worktree with new branch
    let status = Command::new("git")
        .args(["worktree", "add", "-b", branch])
        .arg(&worktree_path)
        .current_dir(root_dir)
        .status()?;

    if !status.success() {
        // Branch might already exist — try without -b
        let status = Command::new("git")
            .args(["worktree", "add"])
            .arg(&worktree_path)
            .arg(branch)
            .current_dir(root_dir)
            .status()?;

        if !status.success() {
            anyhow::bail!("Failed to create worktree for branch '{}'", branch);
        }
    }

    Ok(worktree_path)
}
```

## `.env` File Copying

After creating a worktree, copy environment files from the main worktree based on
`envCopyPatterns` in the project config:

```rust
use std::fs;

fn copy_env_files(
    root_dir: &Path,
    worktree_path: &Path,
    patterns: &[String],
) -> Result<()> {
    for pattern in patterns {
        // Simple file name matching (not full glob for now)
        let source = root_dir.join(pattern);
        if source.exists() {
            let dest = worktree_path.join(pattern);
            // Create parent dirs if needed
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&source, &dest)?;
        }
    }
    Ok(())
}
```

Common patterns: `[".env", ".env.local", ".env.development"]`

## Listing Worktrees

```rust
fn list_worktrees(root_dir: &Path) -> Result<Vec<WorktreeInfo>> {
    let output = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(root_dir)
        .output()?;

    let stdout = String::from_utf8(output.stdout)?;
    let mut worktrees = Vec::new();
    let mut current = WorktreeInfo::default();

    for line in stdout.lines() {
        if line.starts_with("worktree ") {
            if !current.path.as_os_str().is_empty() {
                worktrees.push(current);
                current = WorktreeInfo::default();
            }
            current.path = PathBuf::from(line.strip_prefix("worktree ").unwrap());
        } else if line.starts_with("branch ") {
            current.branch = line.strip_prefix("branch refs/heads/").unwrap_or("").to_string();
        } else if line == "bare" {
            current.is_bare = true;
        }
    }
    if !current.path.as_os_str().is_empty() {
        worktrees.push(current);
    }

    Ok(worktrees)
}

#[derive(Debug, Default)]
struct WorktreeInfo {
    path: PathBuf,
    branch: String,
    is_bare: bool,
}
```

## Removing a Worktree

```rust
fn remove_worktree(root_dir: &Path, worktree_path: &Path, force: bool) -> Result<()> {
    // Check for uncommitted changes
    if !force {
        let output = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(worktree_path)
            .output()?;

        if !output.stdout.is_empty() {
            anyhow::bail!(
                "Worktree has uncommitted changes. Use --force to override."
            );
        }
    }

    let mut cmd = Command::new("git");
    cmd.args(["worktree", "remove"]);
    if force {
        cmd.arg("--force");
    }
    cmd.arg(worktree_path)
        .current_dir(root_dir)
        .status()?;

    Ok(())
}
```

## Integration Order

When creating a branch:
1. Create git worktree (`git worktree add`)
2. Copy `.env` files from main
3. Create tmux session for the branch
4. Create configured windows

When removing a branch:
1. Kill tmux session (and all windows/tasks)
2. Remove git worktree (`git worktree remove`)
3. Update Opera state

## Edge Cases

- **Branch already exists**: Try `git worktree add <path> <branch>` without `-b` flag
- **Detached HEAD**: Worktree can end up in detached HEAD if branch was deleted; handle gracefully
- **Stale worktrees**: If a worktree directory was manually deleted, run `git worktree prune` first
- **Main branch**: Never create a worktree for the default branch — it uses `rootDir` directly
- **Nested worktrees**: Git doesn't support worktrees inside worktrees; ensure `rootDir` isn't
  already a worktree of another repo
