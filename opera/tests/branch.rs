//! Integration tests for branch:* commands and their underlying git/tmux utilities.
//!
//! Each test uses a unique project name to get its own tmux socket,
//! and a temp dir for git repos and state. Cleanup happens in Drop.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tokio::sync::Mutex;

use opera_lib::config::{OperaConfig, ProjectConfig, WindowEntry};
use opera_lib::state::{AppState, OperaState};
use opera_lib::{git, tmux};

/// Helper that tracks a test project's tmux socket and cleans it up on drop.
struct TestProject {
    name: String,
    _temp_dir: tempfile::TempDir,
    root_dir: PathBuf,
    state_path: PathBuf,
}

impl TestProject {
    fn new(suffix: &str) -> Self {
        let temp_dir = tempfile::tempdir().expect("failed to create temp dir");
        let root_dir = temp_dir.path().join("repo");
        let state_path = temp_dir.path().join("state.json");

        // Init a git repo
        Command::new("git")
            .args(["init", root_dir.to_str().unwrap()])
            .output()
            .expect("git init failed");

        // Need at least one commit for worktrees to work
        Command::new("git")
            .args([
                "-C",
                root_dir.to_str().unwrap(),
                "commit",
                "--allow-empty",
                "-m",
                "init",
            ])
            .output()
            .expect("git commit failed");

        Self {
            name: format!("test-br-{suffix}"),
            _temp_dir: temp_dir,
            root_dir,
            state_path,
        }
    }

    fn root_str(&self) -> &str {
        self.root_dir.to_str().unwrap()
    }

    fn config(&self, windows: Vec<WindowEntry>) -> OperaConfig {
        self.config_with_env(windows, vec![])
    }

    fn config_with_env(&self, windows: Vec<WindowEntry>, env_files: Vec<String>) -> OperaConfig {
        let mut projects = HashMap::new();
        projects.insert(
            self.name.clone(),
            ProjectConfig {
                root: self.root_str().to_string(),
                default_branch: "main".to_string(),
                windows,
                env_files,
                setup_command: None,
                claude_mode: Default::default(),
            },
        );
        OperaConfig {
            projects,
            socket_dir: self._temp_dir.path().to_string_lossy().to_string(),
            bot_socket: "/tmp/nonexistent-bot.sock".to_string(),
            telegram: None,
            log_level: opera_lib::config::LogLevel::Info,
        }
    }

    fn app_state(&self, config: OperaConfig) -> Arc<Mutex<AppState>> {
        let state = OperaState::default();
        Arc::new(Mutex::new(AppState::new(
            config,
            state,
            self.state_path.clone(),
        )))
    }

    /// Start the project (creates tmux socket + default session) so branch commands work.
    async fn start_project(&self, app_state: &Arc<Mutex<AppState>>) {
        let payload = serde_json::json!({ "project": self.name });
        let resp =
            opera_lib::commands::project::handle_start(&payload, app_state).await;
        assert!(resp.ok, "project start failed: {:?}", resp.error);
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        // Kill tmux server for this test project
        let _ = tmux::tmux(&self.name).args(["kill-server"]).output();
    }
}

/// Helper to get tmux windows for a session as a vec of names.
fn get_window_names(project: &str, session: &str) -> Vec<String> {
    let output = tmux::tmux(project)
        .args(["list-windows", "-t", session, "-F", "#{window_name}"])
        .output()
        .expect("list-windows failed");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect()
}

// =============================================================================
// git.rs function tests
// =============================================================================

#[test]
fn create_worktree_new_branch() {
    let tp = TestProject::new("cw-new");
    let target = tp._temp_dir.path().join("wt-feat");
    let result = git::create_worktree(tp.root_str(), "feat", target.to_str().unwrap());
    assert!(result.is_ok(), "create_worktree failed: {:?}", result.err());
    assert!(target.exists());

    // Verify the branch exists
    let worktrees = git::list_worktrees(tp.root_str()).unwrap();
    let branches: Vec<&str> = worktrees.iter().map(|w| w.branch.as_str()).collect();
    assert!(branches.contains(&"feat"));
}

#[test]
fn create_worktree_existing_branch() {
    let tp = TestProject::new("cw-exist");

    // Create a branch first (without a worktree)
    let output = Command::new("git")
        .args(["-C", tp.root_str(), "branch", "existing-br"])
        .output()
        .unwrap();
    assert!(output.status.success());

    let target = tp._temp_dir.path().join("wt-existing");
    let result = git::create_worktree(tp.root_str(), "existing-br", target.to_str().unwrap());
    assert!(result.is_ok(), "create_worktree failed: {:?}", result.err());
    assert!(target.exists());
}

#[test]
fn is_worktree_dirty_clean() {
    let tp = TestProject::new("dirty-clean");
    let result = git::is_worktree_dirty(tp.root_str());
    assert!(result.is_ok());
    assert!(!result.unwrap(), "expected clean worktree");
}

#[test]
fn is_worktree_dirty_with_changes() {
    let tp = TestProject::new("dirty-changes");

    // Create an untracked file
    std::fs::write(tp.root_dir.join("dirty.txt"), "hello").unwrap();

    let result = git::is_worktree_dirty(tp.root_str());
    assert!(result.is_ok());
    assert!(result.unwrap(), "expected dirty worktree");
}

#[test]
fn remove_worktree_clean() {
    let tp = TestProject::new("rm-clean");
    let target = tp._temp_dir.path().join("wt-to-remove");
    git::create_worktree(tp.root_str(), "to-remove", target.to_str().unwrap()).unwrap();
    assert!(target.exists());

    let result = git::remove_worktree(tp.root_str(), target.to_str().unwrap(), false);
    assert!(result.is_ok(), "remove_worktree failed: {:?}", result.err());
    assert!(!target.exists());
}

#[test]
fn remove_worktree_force() {
    let tp = TestProject::new("rm-force");
    let target = tp._temp_dir.path().join("wt-force-rm");
    git::create_worktree(tp.root_str(), "force-rm", target.to_str().unwrap()).unwrap();

    // Make it dirty
    std::fs::write(target.join("dirty.txt"), "hello").unwrap();

    let result = git::remove_worktree(tp.root_str(), target.to_str().unwrap(), true);
    assert!(result.is_ok(), "force remove failed: {:?}", result.err());
    assert!(!target.exists());
}

#[test]
fn copy_env_files_copies_existing() {
    let tp = TestProject::new("env-copy");
    let target = tp._temp_dir.path().join("wt-env");
    git::create_worktree(tp.root_str(), "env-br", target.to_str().unwrap()).unwrap();

    // Create env files in source
    std::fs::write(tp.root_dir.join(".env"), "SECRET=123").unwrap();
    std::fs::create_dir_all(tp.root_dir.join("config")).unwrap();
    std::fs::write(tp.root_dir.join("config/.env.local"), "LOCAL=456").unwrap();

    let env_files = vec![".env".to_string(), "config/.env.local".to_string()];
    let result = git::copy_env_files(tp.root_str(), target.to_str().unwrap(), &env_files);
    assert!(result.is_ok(), "copy_env_files failed: {:?}", result.err());

    assert_eq!(
        std::fs::read_to_string(target.join(".env")).unwrap(),
        "SECRET=123"
    );
    assert_eq!(
        std::fs::read_to_string(target.join("config/.env.local")).unwrap(),
        "LOCAL=456"
    );
}

#[test]
fn copy_env_files_skips_missing() {
    let tp = TestProject::new("env-skip");
    let target = tp._temp_dir.path().join("wt-env-skip");
    git::create_worktree(tp.root_str(), "env-skip-br", target.to_str().unwrap()).unwrap();

    let env_files = vec![".env".to_string(), ".env.local".to_string()];
    let result = git::copy_env_files(tp.root_str(), target.to_str().unwrap(), &env_files);
    assert!(result.is_ok(), "copy_env_files should succeed even if files don't exist");

    // Neither file should exist in target (since they don't exist in source)
    assert!(!target.join(".env").exists());
    assert!(!target.join(".env.local").exists());
}

// =============================================================================
// branch:create tests
// =============================================================================

#[tokio::test]
async fn create_branch_creates_worktree_and_session() {
    let tp = TestProject::new("bc-create");
    let config = tp.config(vec!["editor".into(), "server".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "feature-x",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    assert_eq!(data["branch"], "feature-x");

    // Verify worktree directory exists
    let wt_path = PathBuf::from(data["worktreePath"].as_str().unwrap());
    assert!(wt_path.exists(), "worktree directory should exist");

    // Verify tmux session exists with correct windows
    let session = tmux::session_name(&tp.name, "feature-x");
    assert!(tmux::session_exists(&tp.name, &session));
    let windows = get_window_names(&tp.name, &session);
    assert_eq!(windows, vec!["editor", "server"]);
}

#[tokio::test]
async fn create_branch_persists_state() {
    let tp = TestProject::new("bc-persist");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "feat-persist",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    // Read persisted state
    let contents = std::fs::read_to_string(&tp.state_path).expect("state file not written");
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();

    let branch = &state["projects"][&tp.name]["branches"]["feat-persist"];
    assert!(branch.is_object(), "branch should be in persisted state");
    assert_eq!(branch["status"], "active");
    assert_eq!(branch["name"], "feat-persist");
    assert!(branch["worktreePath"].is_string());
    let expected_session = tmux::session_name(&tp.name, "feat-persist");
    assert_eq!(branch["tmuxSession"], expected_session);
}

#[tokio::test]
async fn create_branch_copies_env_files() {
    let tp = TestProject::new("bc-env");
    let config = tp.config_with_env(vec!["editor".into()], vec![".env".to_string()]);

    // Create .env in source
    std::fs::write(tp.root_dir.join(".env"), "KEY=value").unwrap();

    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "feat-env",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let wt_path = PathBuf::from(resp.data.unwrap()["worktreePath"].as_str().unwrap());
    assert_eq!(
        std::fs::read_to_string(wt_path.join(".env")).unwrap(),
        "KEY=value"
    );
}

#[tokio::test]
async fn create_branch_duplicate_errors() {
    let tp = TestProject::new("bc-dup");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "dup-branch",
    });

    // First create succeeds
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok);

    // Second create should fail
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("already exists"));
}

#[tokio::test]
async fn create_branch_project_not_started_errors() {
    let tp = TestProject::new("bc-nostart");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);
    // Don't start project

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "feat",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not started"));
}

#[tokio::test]
async fn create_branch_unknown_project_errors() {
    let tp = TestProject::new("bc-unknown");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({
        "project": "nonexistent",
        "branch": "feat",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not found in config"));
}

// =============================================================================
// branch:start tests
// =============================================================================

#[tokio::test]
async fn start_branch_returns_attach_command() {
    let tp = TestProject::new("bs-attach");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a branch first
    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "feat-start",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok);

    // Now start it
    let resp = opera_lib::commands::branch::handle_start(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    let attach = data["attach"].as_str().unwrap();
    assert!(attach.contains("tmux -L"));
    let expected_session = tmux::session_name(&tp.name, "feat-start");
    assert!(attach.contains(&format!("attach -t {expected_session}")));
}

#[tokio::test]
async fn start_branch_unknown_branch_errors() {
    let tp = TestProject::new("bs-unknown");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "nonexistent",
    });
    let resp = opera_lib::commands::branch::handle_start(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not found"));
}

// =============================================================================
// branch:remove tests
// =============================================================================

#[tokio::test]
async fn remove_branch_removes_worktree_and_session() {
    let tp = TestProject::new("br-remove");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a branch
    let create_payload = serde_json::json!({
        "project": tp.name,
        "branch": "to-remove",
    });
    let resp = opera_lib::commands::branch::handle_create(&create_payload, &app_state).await;
    assert!(resp.ok);
    let wt_path = PathBuf::from(resp.data.unwrap()["worktreePath"].as_str().unwrap());
    assert!(wt_path.exists());
    let session = tmux::session_name(&tp.name, "to-remove");
    assert!(tmux::session_exists(&tp.name, &session));

    // Remove it
    let remove_payload = serde_json::json!({
        "project": tp.name,
        "branch": "to-remove",
    });
    let resp = opera_lib::commands::branch::handle_remove(&remove_payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    assert!(!wt_path.exists(), "worktree should be removed");
    assert!(
        !tmux::session_exists(&tp.name, &session),
        "tmux session should be removed"
    );
}

#[tokio::test]
async fn remove_branch_blocks_on_dirty_worktree() {
    let tp = TestProject::new("br-dirty");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a branch
    let create_payload = serde_json::json!({
        "project": tp.name,
        "branch": "dirty-br",
    });
    let resp = opera_lib::commands::branch::handle_create(&create_payload, &app_state).await;
    assert!(resp.ok);
    let wt_path = PathBuf::from(resp.data.unwrap()["worktreePath"].as_str().unwrap());

    // Make it dirty
    std::fs::write(wt_path.join("dirty.txt"), "uncommitted").unwrap();

    // Try to remove without force
    let remove_payload = serde_json::json!({
        "project": tp.name,
        "branch": "dirty-br",
    });
    let resp = opera_lib::commands::branch::handle_remove(&remove_payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("uncommitted changes"));
}

#[tokio::test]
async fn remove_branch_force_removes_dirty() {
    let tp = TestProject::new("br-force");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a branch
    let create_payload = serde_json::json!({
        "project": tp.name,
        "branch": "force-br",
    });
    let resp = opera_lib::commands::branch::handle_create(&create_payload, &app_state).await;
    assert!(resp.ok);
    let wt_path = PathBuf::from(resp.data.unwrap()["worktreePath"].as_str().unwrap());

    // Make it dirty
    std::fs::write(wt_path.join("dirty.txt"), "uncommitted").unwrap();

    // Force remove
    let remove_payload = serde_json::json!({
        "project": tp.name,
        "branch": "force-br",
        "force": true,
    });
    let resp = opera_lib::commands::branch::handle_remove(&remove_payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);
    assert!(!wt_path.exists());
}

#[tokio::test]
async fn remove_branch_persists_state() {
    let tp = TestProject::new("br-rm-persist");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a branch
    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "rm-persist",
    });
    let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
    assert!(resp.ok);

    // Verify it's in state
    let contents = std::fs::read_to_string(&tp.state_path).unwrap();
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();
    assert!(state["projects"][&tp.name]["branches"]["rm-persist"].is_object());

    // Remove it
    let resp = opera_lib::commands::branch::handle_remove(&payload, &app_state).await;
    assert!(resp.ok);

    // Verify it's gone from state
    let contents = std::fs::read_to_string(&tp.state_path).unwrap();
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();
    assert!(state["projects"][&tp.name]["branches"]["rm-persist"].is_null());
}

#[tokio::test]
async fn remove_default_branch_errors() {
    let tp = TestProject::new("br-rm-default");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
    });
    let resp = opera_lib::commands::branch::handle_remove(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("Cannot remove default branch"));
}

// =============================================================================
// branch:list tests
// =============================================================================

#[tokio::test]
async fn list_branches_returns_all() {
    let tp = TestProject::new("bl-list");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create some branches
    for branch in &["feat-a", "feat-b"] {
        let payload = serde_json::json!({
            "project": tp.name,
            "branch": branch,
        });
        let resp = opera_lib::commands::branch::handle_create(&payload, &app_state).await;
        assert!(resp.ok, "create {branch} failed: {:?}", resp.error);
    }

    // List branches
    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::branch::handle_list(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    let branches = data["branches"].as_array().unwrap();

    let names: Vec<&str> = branches
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"main"), "should include default branch");
    assert!(names.contains(&"feat-a"));
    assert!(names.contains(&"feat-b"));
}

#[tokio::test]
async fn list_branches_unknown_project_errors() {
    let tp = TestProject::new("bl-unknown");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": "nonexistent" });
    let resp = opera_lib::commands::branch::handle_list(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not found"));
}
