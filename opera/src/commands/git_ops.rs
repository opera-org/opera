use std::process::Command;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::socket::SocketResponse;
use crate::state::AppState;

/// Helper: resolve the worktree path for a project + branch.
fn resolve_worktree_path(app: &AppState, project: &str, branch: &str) -> Result<String, SocketResponse> {
    let project_config = app.config.projects.get(project).ok_or_else(|| {
        SocketResponse::error(format!("Project '{project}' not found in config"))
    })?;

    let project_state = app.state.projects.get(project).ok_or_else(|| {
        SocketResponse::error(format!("Project '{project}' not found in state"))
    })?;

    let branch_state = project_state.branches.get(branch).ok_or_else(|| {
        SocketResponse::error(format!("Branch '{branch}' not found in project '{project}'"))
    })?;

    let dir = branch_state
        .worktree_path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| project_config.root.clone());

    Ok(dir)
}

/// Helper: extract project + branch from payload.
fn extract_project_branch(payload: &serde_json::Value) -> Result<(String, String), SocketResponse> {
    let project = payload
        .get("project")
        .and_then(|v| v.as_str())
        .ok_or_else(|| SocketResponse::error("Missing 'project' in payload"))?
        .to_string();
    let branch = payload
        .get("branch")
        .and_then(|v| v.as_str())
        .ok_or_else(|| SocketResponse::error("Missing 'branch' in payload"))?
        .to_string();
    Ok((project, branch))
}

/// Run a git command in the given directory, return stdout (or error with stderr).
fn run_git(dir: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd_args = vec!["-C", dir];
    cmd_args.extend_from_slice(args);

    let output = Command::new("git")
        .args(&cmd_args)
        .output()
        .map_err(|e| format!("Failed to run git: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {} failed: {}", args.first().unwrap_or(&""), stderr));
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub async fn handle_diff(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let (project, branch) = match extract_project_branch(payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let app = app_state.lock().await;
    let dir = match resolve_worktree_path(&app, &project, &branch) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    drop(app);

    // Combine staged + unstaged diff
    let staged = run_git(&dir, &["diff", "--cached"]);
    let unstaged = run_git(&dir, &["diff"]);

    match (staged, unstaged) {
        (Ok(s), Ok(u)) => {
            let mut output = String::new();
            if !s.is_empty() {
                output.push_str("=== Staged ===\n");
                output.push_str(&s);
            }
            if !u.is_empty() {
                if !output.is_empty() {
                    output.push('\n');
                }
                output.push_str("=== Unstaged ===\n");
                output.push_str(&u);
            }
            if output.is_empty() {
                output = "No changes.".to_string();
            }
            SocketResponse::success(serde_json::json!({ "output": output }))
        }
        (Err(e), _) | (_, Err(e)) => SocketResponse::error(e),
    }
}

pub async fn handle_files(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let (project, branch) = match extract_project_branch(payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let app = app_state.lock().await;
    let dir = match resolve_worktree_path(&app, &project, &branch) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    drop(app);

    // git diff --stat for summary + git status --porcelain for untracked
    let stat = run_git(&dir, &["diff", "--stat", "HEAD"]);
    let porcelain = run_git(&dir, &["status", "--porcelain"]);

    match (stat, porcelain) {
        (Ok(s), Ok(p)) => {
            let output = if !p.is_empty() {
                format!("{}\n{}", p.trim(), if !s.is_empty() { format!("\n{}", s.trim()) } else { String::new() })
            } else if !s.is_empty() {
                s.trim().to_string()
            } else {
                "No changed files.".to_string()
            };
            SocketResponse::success(serde_json::json!({ "output": output }))
        }
        (Err(e), _) | (_, Err(e)) => SocketResponse::error(e),
    }
}

pub async fn handle_stage(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let (project, branch) = match extract_project_branch(payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let app = app_state.lock().await;
    let dir = match resolve_worktree_path(&app, &project, &branch) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    drop(app);

    match run_git(&dir, &["add", "-A"]) {
        Ok(_) => {
            // Show what was staged
            match run_git(&dir, &["diff", "--cached", "--stat"]) {
                Ok(stat) => {
                    let output = if stat.is_empty() {
                        "Nothing to stage.".to_string()
                    } else {
                        format!("Staged:\n{}", stat.trim())
                    };
                    SocketResponse::success(serde_json::json!({ "output": output }))
                }
                Err(_) => SocketResponse::success(serde_json::json!({ "output": "Changes staged." })),
            }
        }
        Err(e) => SocketResponse::error(e),
    }
}

pub async fn handle_commit(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let (project, branch) = match extract_project_branch(payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let message = match payload.get("message").and_then(|v| v.as_str()) {
        Some(m) => m.to_string(),
        None => return SocketResponse::error("Missing 'message' in payload"),
    };

    let app = app_state.lock().await;
    let dir = match resolve_worktree_path(&app, &project, &branch) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    drop(app);

    match run_git(&dir, &["commit", "-m", &message]) {
        Ok(output) => SocketResponse::success(serde_json::json!({ "output": output.trim() })),
        Err(e) => SocketResponse::error(e),
    }
}

pub async fn handle_push(
    payload: &serde_json::Value,
    app_state: &Arc<Mutex<AppState>>,
) -> SocketResponse {
    let (project, branch) = match extract_project_branch(payload) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let app = app_state.lock().await;
    let dir = match resolve_worktree_path(&app, &project, &branch) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    drop(app);

    // git push -u origin <branch>
    // Note: push outputs to stderr, so we need to capture both
    let cmd_args = vec!["-C", &*dir, "push", "-u", "origin", &*branch];
    let output = Command::new("git")
        .args(&cmd_args)
        .output();

    match output {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            if o.status.success() {
                // git push outputs useful info to stderr
                let msg = if !stderr.is_empty() {
                    stderr.trim().to_string()
                } else if !stdout.is_empty() {
                    stdout.trim().to_string()
                } else {
                    format!("Pushed {branch} to origin.")
                };
                SocketResponse::success(serde_json::json!({ "output": msg }))
            } else {
                SocketResponse::error(format!("git push failed: {}", stderr.trim()))
            }
        }
        Err(e) => SocketResponse::error(format!("Failed to run git push: {e}")),
    }
}
