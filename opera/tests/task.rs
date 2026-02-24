//! Integration tests for task:* commands and their underlying tmux utilities.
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
use opera_lib::tmux;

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
            name: format!("test-task-{suffix}"),
            _temp_dir: temp_dir,
            root_dir,
            state_path,
        }
    }

    fn root_str(&self) -> &str {
        self.root_dir.to_str().unwrap()
    }

    fn config(&self, windows: Vec<WindowEntry>) -> OperaConfig {
        let mut projects = HashMap::new();
        projects.insert(
            self.name.clone(),
            ProjectConfig {
                root: self.root_str().to_string(),
                default_branch: "main".to_string(),
                windows,
                env_files: vec![],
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

    /// Start the project (creates tmux socket + default session) so task commands work.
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

// =============================================================================
// task:create tests
// =============================================================================

#[tokio::test]
async fn create_task_creates_tmux_window() {
    let tp = TestProject::new("tc-create");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
        "task": "fix-bug",
    });
    let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    assert_eq!(data["task"], "fix-bug");
    assert_eq!(data["branch"], "main");

    // Verify tmux window exists
    let session = tmux::session_name(&tp.name, "main");
    let windows = tmux::list_windows(&tp.name, &session).unwrap();
    assert!(
        windows.contains(&"fix-bug".to_string()),
        "expected 'fix-bug' in windows: {:?}",
        windows
    );
}

#[tokio::test]
async fn create_task_persists_state() {
    let tp = TestProject::new("tc-persist");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
        "task": "write-tests",
    });
    let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    // Read persisted state
    let contents = std::fs::read_to_string(&tp.state_path).expect("state file not written");
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();

    let task = &state["projects"][&tp.name]["branches"]["main"]["tasks"]["write-tests"];
    assert!(task.is_object(), "task should be in persisted state");
    assert_eq!(task["name"], "write-tests");
    assert_eq!(task["tmuxWindow"], "write-tests");
    assert_eq!(task["mode"], "interactive");
    assert!(task["claudeSessionId"].is_null());
}

#[tokio::test]
async fn create_task_duplicate_errors() {
    let tp = TestProject::new("tc-dup");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
        "task": "dup-task",
    });

    // First create succeeds
    let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
    assert!(resp.ok);

    // Second create should fail
    let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("already exists"));
}

#[tokio::test]
async fn create_task_unknown_branch_errors() {
    let tp = TestProject::new("tc-nobranch");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "nonexistent",
        "task": "some-task",
    });
    let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not found"));
}

// =============================================================================
// task:remove tests
// =============================================================================

#[tokio::test]
async fn remove_task_kills_window_and_removes_state() {
    let tp = TestProject::new("tr-remove");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create a task first
    let create_payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
        "task": "to-remove",
    });
    let resp = opera_lib::commands::task::handle_create(&create_payload, &app_state).await;
    assert!(resp.ok, "create failed: {:?}", resp.error);

    // Verify window exists
    let session = tmux::session_name(&tp.name, "main");
    let windows = tmux::list_windows(&tp.name, &session).unwrap();
    assert!(windows.contains(&"to-remove".to_string()));

    // Remove the task
    let remove_payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
        "task": "to-remove",
    });
    let resp = opera_lib::commands::task::handle_remove(&remove_payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    assert_eq!(data["status"], "removed");

    // Verify window is gone
    let windows = tmux::list_windows(&tp.name, &session).unwrap();
    assert!(
        !windows.contains(&"to-remove".to_string()),
        "window should be removed, got: {:?}",
        windows
    );

    // Verify state is cleaned up
    let contents = std::fs::read_to_string(&tp.state_path).unwrap();
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();
    let task = &state["projects"][&tp.name]["branches"]["main"]["tasks"]["to-remove"];
    assert!(task.is_null(), "task should be removed from persisted state");
}

// =============================================================================
// task:list tests
// =============================================================================

#[tokio::test]
async fn list_tasks_returns_all() {
    let tp = TestProject::new("tl-list");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    // Create some tasks
    for task in &["task-a", "task-b"] {
        let payload = serde_json::json!({
            "project": tp.name,
            "branch": "main",
            "task": task,
        });
        let resp = opera_lib::commands::task::handle_create(&payload, &app_state).await;
        assert!(resp.ok, "create {task} failed: {:?}", resp.error);
    }

    // List tasks
    let payload = serde_json::json!({
        "project": tp.name,
        "branch": "main",
    });
    let resp = opera_lib::commands::task::handle_list(&payload, &app_state).await;
    assert!(resp.ok, "expected ok, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    let tasks = data["tasks"].as_array().unwrap();

    let names: Vec<&str> = tasks
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"task-a"));
    assert!(names.contains(&"task-b"));
}

// =============================================================================
// tmux::list_windows tests
// =============================================================================

#[tokio::test]
async fn tmux_list_windows_works() {
    let tp = TestProject::new("tl-win");
    let config = tp.config(vec!["editor".into(), "server".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let session = tmux::session_name(&tp.name, "main");
    let windows = tmux::list_windows(&tp.name, &session).unwrap();
    assert_eq!(windows, vec!["editor", "server"]);
}

#[tokio::test]
async fn tmux_list_windows_nonexistent_session_returns_empty() {
    let tp = TestProject::new("tl-nowin");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);
    tp.start_project(&app_state).await;

    let windows = tmux::list_windows(&tp.name, "nonexistent").unwrap();
    assert!(windows.is_empty());
}
