//! Integration tests for `opera <project> start` (project:start handler).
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
            .args(["-C", root_dir.to_str().unwrap(), "commit", "--allow-empty", "-m", "init"])
            .output()
            .expect("git commit failed");

        Self {
            name: format!("test-{suffix}"),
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

    /// Create a git worktree branch in the temp dir.
    fn add_worktree(&self, branch: &str) -> PathBuf {
        let wt_path = self._temp_dir.path().join(format!("wt-{branch}"));
        let output = Command::new("git")
            .args([
                "-C",
                self.root_str(),
                "worktree",
                "add",
                wt_path.to_str().unwrap(),
                "-b",
                branch,
            ])
            .output()
            .expect("git worktree add failed");
        assert!(output.status.success(), "git worktree add failed: {}", String::from_utf8_lossy(&output.stderr));
        wt_path
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        // Kill tmux server for this test project
        let _ = tmux::tmux(&self.name)
            .args(["kill-server"])
            .output();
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

/// Helper to get the pane working directory for a window (canonicalized).
fn get_pane_dir(project: &str, target: &str) -> PathBuf {
    let output = tmux::tmux(project)
        .args(["display", "-t", target, "-p", "#{pane_current_path}"])
        .output()
        .expect("display failed");
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let p = PathBuf::from(raw);
    p.canonicalize().unwrap_or(p)
}

/// Canonicalize a path for comparison (resolves macOS /var -> /private/var symlinks).
fn canon(p: &std::path::Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

// --- Tests ---

#[tokio::test]
async fn start_creates_session_with_configured_windows() {
    let tp = TestProject::new("windows");
    let config = tp.config(vec!["editor".into(), "server".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;

    assert!(resp.ok, "expected ok response, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    assert_eq!(data["status"], "started");

    // Verify tmux has the right windows
    let session = tmux::session_name(&tp.name, "main");
    let windows = get_window_names(&tp.name, &session);
    assert_eq!(windows, vec!["editor", "server"]);
}

#[tokio::test]
async fn start_creates_session_with_no_windows() {
    let tp = TestProject::new("nowin");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;

    assert!(resp.ok, "expected ok response, got: {:?}", resp.error);

    // Session exists with one default window
    let session = tmux::session_name(&tp.name, "main");
    assert!(tmux::session_exists(&tp.name, &session));
}

#[tokio::test]
async fn start_is_idempotent() {
    let tp = TestProject::new("idempotent");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });

    // First start
    let resp1 = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(resp1.ok);
    assert_eq!(resp1.data.as_ref().unwrap()["status"], "started");

    // Second start — should not fail, should report already running
    let resp2 = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(resp2.ok);
    assert_eq!(resp2.data.as_ref().unwrap()["status"], "already_running");

    // Still only one session with the right windows
    let sessions = tmux::list_sessions(&tp.name).unwrap();
    let expected_session = tmux::session_name(&tp.name, "main");
    assert_eq!(sessions, vec![expected_session.clone()]);
    let windows = get_window_names(&tp.name, &expected_session);
    assert_eq!(windows, vec!["editor"]);
}

#[tokio::test]
async fn start_discovers_worktree_branches() {
    let tp = TestProject::new("worktrees");
    let wt_path = tp.add_worktree("feature-x");

    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;

    assert!(resp.ok, "expected ok response, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    let sessions: Vec<String> = data["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    // Response contains branch names
    assert!(sessions.contains(&"main".to_string()));
    assert!(sessions.contains(&"feature-x".to_string()));

    // Both tmux sessions exist (with project/branch naming)
    let main_session = tmux::session_name(&tp.name, "main");
    let feature_session = tmux::session_name(&tp.name, "feature-x");
    assert!(tmux::session_exists(&tp.name, &main_session));
    assert!(tmux::session_exists(&tp.name, &feature_session));

    // feature-x session points to its worktree directory
    let dir = get_pane_dir(&tp.name, &format!("{feature_session}:editor"));
    assert_eq!(dir, canon(&wt_path));
}

#[tokio::test]
async fn start_working_directory_is_correct() {
    let tp = TestProject::new("cwd");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(resp.ok);

    let session = tmux::session_name(&tp.name, "main");
    let dir = get_pane_dir(&tp.name, &format!("{session}:editor"));
    assert_eq!(dir, canon(&tp.root_dir));
}

#[tokio::test]
async fn start_unknown_project_errors() {
    let tp = TestProject::new("unknown");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": "does-not-exist" });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;

    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("not found in config"));
}

#[tokio::test]
async fn start_missing_project_field_errors() {
    let tp = TestProject::new("nopayload");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({});
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;

    assert!(!resp.ok);
    assert!(resp.error.unwrap().contains("Missing"));
}

#[tokio::test]
async fn start_persists_state() {
    let tp = TestProject::new("persist");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(resp.ok);

    // Read persisted state file
    let contents = std::fs::read_to_string(&tp.state_path).expect("state file not written");
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();

    let project = &state["projects"][&tp.name];
    assert_eq!(project["status"], "active");
    assert_eq!(project["tmuxSocket"], format!("opera-{}", tp.name));
    assert!(project["branches"]["main"].is_object());
    assert_eq!(project["branches"]["main"]["status"], "active");
}

#[tokio::test]
async fn start_with_multiple_worktrees_persists_all_branches() {
    let tp = TestProject::new("multi-persist");
    tp.add_worktree("branch-a");
    tp.add_worktree("branch-b");

    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    let payload = serde_json::json!({ "project": tp.name });
    let resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(resp.ok);

    let contents = std::fs::read_to_string(&tp.state_path).unwrap();
    let state: serde_json::Value = serde_json::from_str(&contents).unwrap();
    let branches = state["projects"][&tp.name]["branches"].as_object().unwrap();

    assert!(branches.contains_key("main"));
    assert!(branches.contains_key("branch-a"));
    assert!(branches.contains_key("branch-b"));
}

// --- project:list tests ---

#[tokio::test]
async fn list_returns_all_config_projects() {
    let tp = TestProject::new("list-all");
    // Build a config with two projects
    let mut projects = HashMap::new();
    projects.insert(
        "alpha".to_string(),
        ProjectConfig {
            root: tp.root_str().to_string(),
            default_branch: "main".to_string(),
            windows: vec![],
            env_files: vec![],
            setup_command: None,
            claude_mode: Default::default(),
        },
    );
    projects.insert(
        "beta".to_string(),
        ProjectConfig {
            root: tp.root_str().to_string(),
            default_branch: "main".to_string(),
            windows: vec![],
            env_files: vec![],
            setup_command: None,
            claude_mode: Default::default(),
        },
    );
    let config = OperaConfig {
        projects,
        socket_dir: tp._temp_dir.path().to_string_lossy().to_string(),
        bot_socket: "/tmp/nonexistent-bot.sock".to_string(),
        telegram: None,
        log_level: opera_lib::config::LogLevel::Info,
    };
    let app_state = tp.app_state(config);

    let resp = opera_lib::commands::project::handle_list(&serde_json::json!({}), &app_state).await;
    assert!(resp.ok, "expected ok response, got: {:?}", resp.error);

    let data = resp.data.unwrap();
    let project_list = data["projects"].as_array().unwrap();
    assert_eq!(project_list.len(), 2);

    let names: Vec<&str> = project_list.iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(names.contains(&"alpha"), "expected 'alpha' in {names:?}");
    assert!(names.contains(&"beta"), "expected 'beta' in {names:?}");
}

#[tokio::test]
async fn list_shows_stopped_for_unstarted() {
    let tp = TestProject::new("list-stopped");
    let config = tp.config(vec![]);
    let app_state = tp.app_state(config);

    // Don't start the project — just list
    let resp = opera_lib::commands::project::handle_list(&serde_json::json!({}), &app_state).await;
    assert!(resp.ok);

    let data = resp.data.unwrap();
    let project_list = data["projects"].as_array().unwrap();
    assert_eq!(project_list.len(), 1);

    let p = &project_list[0];
    assert_eq!(p["status"], "stopped");
    assert_eq!(p["branches"], 0);
    assert_eq!(p["tmuxRunning"], false);
}

#[tokio::test]
async fn list_shows_running_status() {
    let tp = TestProject::new("list-running");
    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    // Start the project first
    let payload = serde_json::json!({ "project": tp.name });
    let start_resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(start_resp.ok);

    // Now list
    let resp = opera_lib::commands::project::handle_list(&serde_json::json!({}), &app_state).await;
    assert!(resp.ok);

    let data = resp.data.unwrap();
    let project_list = data["projects"].as_array().unwrap();
    assert_eq!(project_list.len(), 1);

    let p = &project_list[0];
    assert_eq!(p["status"], "active");
    assert_eq!(p["tmuxRunning"], true);
    assert_eq!(p["branches"], 1); // just "main"
}

#[tokio::test]
async fn list_returns_branch_count() {
    let tp = TestProject::new("list-branches");
    tp.add_worktree("feature-a");
    tp.add_worktree("feature-b");

    let config = tp.config(vec!["editor".into()]);
    let app_state = tp.app_state(config);

    // Start project (discovers worktrees)
    let payload = serde_json::json!({ "project": tp.name });
    let start_resp = opera_lib::commands::project::handle_start(&payload, &app_state).await;
    assert!(start_resp.ok);

    // List and check branch count
    let resp = opera_lib::commands::project::handle_list(&serde_json::json!({}), &app_state).await;
    assert!(resp.ok);

    let data = resp.data.unwrap();
    let project_list = data["projects"].as_array().unwrap();
    let p = &project_list[0];
    assert_eq!(p["branches"], 3); // main + feature-a + feature-b
}

// --- git::list_worktrees tests ---

#[test]
fn list_worktrees_finds_main() {
    let tp = TestProject::new("git-main");
    let worktrees = git::list_worktrees(tp.root_str()).unwrap();

    assert_eq!(worktrees.len(), 1);
    assert_eq!(worktrees[0].branch, "main");
    assert_eq!(canon(&worktrees[0].path), canon(&tp.root_dir));
}

#[test]
fn list_worktrees_finds_additional_branches() {
    let tp = TestProject::new("git-multi");
    let wt_path = tp.add_worktree("feat");

    let worktrees = git::list_worktrees(tp.root_str()).unwrap();
    assert_eq!(worktrees.len(), 2);

    let branches: Vec<&str> = worktrees.iter().map(|w| w.branch.as_str()).collect();
    assert!(branches.contains(&"main"));
    assert!(branches.contains(&"feat"));

    let feat_wt = worktrees.iter().find(|w| w.branch == "feat").unwrap();
    assert_eq!(canon(&feat_wt.path), canon(&wt_path));
}
