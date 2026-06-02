use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use opera_lib::config;
use opera_lib::socket::{send_command, SocketRequest};

const AFTER_HELP: &str = "\
\x1b[1;4mDynamic commands\x1b[0m (positional — not listed above):

  \x1b[1mProject-level:\x1b[0m
    opera <project> start              Start a project (tmux sessions for all branches)
    opera <project> remove             Remove a project

  \x1b[1mBranch-level:\x1b[0m
    opera <project> branch <name>      Create a new branch (worktree + tmux session)
    opera <project> branch ls          List branches in a project
    opera <project> prune [--force]    Remove branches merged into default branch
    opera <project> <branch> start     Attach info for an existing branch
    opera <project> <branch> remove    Remove a branch (worktree + tmux session)

  \x1b[1mTask-level:\x1b[0m
    opera <project> <branch> task <name>    Create a task
    opera <project> <branch> task ls        List tasks
    opera <project> <branch> <task> remove  Remove a task
    opera <project> <branch> <task> claude  Spawn Claude on a task
    opera <project> <branch> <task> stop    Stop Claude on a task

\x1b[1;4mExamples\x1b[0m:
  opera myapp start                    Start project 'myapp'
  opera myapp branch auth-refactor     Create branch 'auth-refactor'
  opera myapp branch ls                List all branches
  opera myapp auth-refactor start      Get attach command for branch
  opera myapp auth-refactor remove     Remove branch 'auth-refactor'

\x1b[1;4mTip\x1b[0m: Run `opera go` to interactively navigate and attach to any branch.";

#[derive(Parser)]
#[command(
    name = "opera",
    version,
    about = "Development workflow orchestrator",
    after_help = AFTER_HELP
)]
struct Cli {
    #[command(subcommand)]
    command: Option<StaticCommand>,
}

#[derive(Subcommand)]
enum StaticCommand {
    /// Initialize a new project (interactive)
    Init,
    /// List all projects
    Ls,
    /// Show system status dashboard
    Status,
    /// Kill server, clear state, and restart fresh
    Reset,
    /// Interactive project/branch navigator — select and attach
    Go,
    /// Enter AFK mode
    Afk,
    /// Return from AFK mode
    Atk,
    /// Generate shell completions
    Completions {
        /// Shell type: bash or zsh
        shell: String,
    },
    /// Handle Claude Code hook notifications
    Notify {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        task: Option<String>,
        /// Pipeline phase: "plan" or "execute" (triggers completion notification to bot)
        #[arg(long)]
        phase: Option<String>,
    },
    /// Project management
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
}

#[derive(Subcommand)]
enum ProjectAction {
    /// Initialize a new project
    Init,
    /// Remove a project
    Remove {
        /// Project name
        name: String,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::from(0),
        Err(e) => {
            eprintln!("Error: {e:#}");
            ExitCode::from(1)
        }
    }
}

async fn run() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    // Early intercept: `opera __complete <subcmd> [args...]`
    if raw_args.first().map(|s| s.as_str()) == Some("__complete") {
        opera_lib::completions::handle_complete(&raw_args[1..]);
        return Ok(());
    }

    // Try static parsing first
    match Cli::try_parse() {
        Ok(cli) => {
            if let Some(cmd) = cli.command {
                return handle_static_command(cmd).await;
            }
            // No subcommand — print help
            let _ = Cli::parse_from(["opera", "--help"]);
            Ok(())
        }
        Err(e)
            if e.kind() == clap::error::ErrorKind::DisplayHelp
                || e.kind() == clap::error::ErrorKind::DisplayVersion =>
        {
            // --help or --version was passed; clap already formatted the output
            let _ = e.print();
            Ok(())
        }
        Err(_) => {
            // Static parsing failed — try dynamic routing
            if raw_args.is_empty() {
                let _ = Cli::parse_from(["opera", "--help"]);
                return Ok(());
            }
            resolve_dynamic_command(&raw_args).await
        }
    }
}

// ---------------------------------------------------------------------------
// Not-yet-implemented helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Static commands
// ---------------------------------------------------------------------------

async fn handle_static_command(cmd: StaticCommand) -> Result<()> {
    match cmd {
        StaticCommand::Init => opera_lib::init::run_init_wizard(),
        StaticCommand::Ls => {
            let request = SocketRequest {
                command: "project:list".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print("project:list", request).await
        }
        StaticCommand::Status => {
            let request = SocketRequest {
                command: "status:get".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print("status:get", request).await
        }
        StaticCommand::Reset => {
            handle_reset()?;
            Ok(())
        }
        StaticCommand::Go => handle_go().await,
        StaticCommand::Afk => {
            let request = SocketRequest {
                command: "afk:enter".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print("afk:enter", request).await
        }
        StaticCommand::Atk => {
            let request = SocketRequest {
                command: "atk:enter".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print("atk:enter", request).await
        }
        StaticCommand::Completions { shell } => {
            match shell.as_str() {
                "zsh" => print!("{}", opera_lib::completions::ZSH_SCRIPT),
                "bash" => print!("{}", opera_lib::completions::BASH_SCRIPT),
                other => anyhow::bail!("Unknown shell '{other}'. Supported: bash, zsh"),
            }
            Ok(())
        }
        StaticCommand::Notify { project, branch, task, phase } => {
            opera_lib::notify::run_notify(project, branch, task, phase)
        }
        StaticCommand::Project { action } => match action {
            ProjectAction::Init => {
                let answers = opera_lib::init::run_project_init_wizard()?;
                let request = SocketRequest {
                    command: "project:init".to_string(),
                    payload: serde_json::json!({
                        "project": answers.name,
                        "root": answers.root,
                        "defaultBranch": answers.default_branch,
                        "windows": answers.windows,
                        "envFiles": answers.env_files,
                        "claudeMode": answers.claude_mode,
                    }),
                };
                send_and_print("project:init", request).await
            }
            ProjectAction::Remove { name } => {
                let request = SocketRequest {
                    command: "project:remove".to_string(),
                    payload: serde_json::json!({ "project": name }),
                };
                send_and_print("project:remove", request).await
            }
        },    }
}

// ---------------------------------------------------------------------------
// Reset
// ---------------------------------------------------------------------------

fn handle_reset() -> Result<()> {
    let cfg = config::load_config().context("Failed to load config")?;
    let socket_dir = PathBuf::from(&cfg.socket_dir);
    let socket_path = socket_dir.join("opera.sock");
    let state_path = socket_dir.join("state.json");

    // 1. Kill all per-project tmux servers
    for project_name in cfg.projects.keys() {
        if opera_lib::tmux::socket_exists(project_name) {
            eprintln!("Killing tmux server for project '{project_name}'...");
            let _ = opera_lib::tmux::kill_project(project_name);
        }
    }

    // 2. Kill opera-server if running
    eprintln!("Killing opera-server...");
    let uid = std::process::Command::new("id").arg("-u").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let _ = std::process::Command::new("pkill")
        .args(["-f", "-U", &uid, "opera-server"])
        .status();
    std::thread::sleep(std::time::Duration::from_millis(300));

    // 3. Remove socket file
    if socket_path.exists() {
        std::fs::remove_file(&socket_path)
            .with_context(|| format!("Failed to remove {}", socket_path.display()))?;
        eprintln!("Removed {}", socket_path.display());
    }

    // 4. Remove state file
    if state_path.exists() {
        std::fs::remove_file(&state_path)
            .with_context(|| format!("Failed to remove {}", state_path.display()))?;
        eprintln!("Removed {}", state_path.display());
    }

    // 5. Restart server
    ensure_server_running(&socket_path)?;
    eprintln!("opera-server restarted.");

    Ok(())
}

// ---------------------------------------------------------------------------
// Interactive navigator: `opera go`
// ---------------------------------------------------------------------------

async fn handle_go() -> Result<()> {
    let cfg = config::load_config().context("Failed to load config")?;
    let opera_state = opera_lib::state::load_state(&cfg).context("Failed to load state")?;

    if cfg.projects.is_empty() {
        anyhow::bail!("No projects configured. Run `opera init` first.");
    }

    // Build project list with metadata
    let mut projects: Vec<(String, usize, bool)> = cfg
        .projects
        .keys()
        .map(|name| {
            let branch_count = opera_state
                .projects
                .get(name)
                .map(|p| p.branches.len())
                .unwrap_or(0);
            let tmux_running = opera_lib::tmux::socket_exists(name);
            (name.clone(), branch_count, tmux_running)
        })
        .collect();
    projects.sort_by(|a, b| a.0.cmp(&b.0));

    loop {
        // Project selection (auto-select if only one)
        let project_name = if projects.len() == 1 {
            projects[0].0.clone()
        } else {
            match select_project(&projects)? {
                Some(name) => name,
                None => return Ok(()), // Ctrl+C / cancelled
            }
        };

        // Auto-start project if tmux isn't running
        if !opera_lib::tmux::socket_exists(&project_name) {
            eprintln!("Starting project '{project_name}'...");
            let path = socket_path()?;
            ensure_server_running(&path)?;
            let start_request = SocketRequest {
                command: "project:start".to_string(),
                payload: serde_json::json!({ "project": project_name }),
            };
            let response = send_command(&path, &start_request).await?;
            if !response.ok {
                let msg = response.error.as_deref().unwrap_or("Unknown error");
                eprintln!("Failed to start project '{project_name}': {msg}");
                if projects.len() == 1 {
                    return Ok(());
                }
                continue;
            }
        }

        // Reload state after potential start
        let fresh_state = opera_lib::state::load_state(&cfg).context("Failed to reload state")?;

        // Build branch list
        let project_state = match fresh_state.projects.get(&project_name) {
            Some(ps) => ps,
            None => {
                eprintln!("No state for project '{project_name}'.");
                if projects.len() == 1 {
                    return Ok(());
                }
                continue;
            }
        };

        let default_branch = cfg
            .projects
            .get(&project_name)
            .map(|c| c.default_branch.as_str())
            .unwrap_or("main");

        let mut branches: Vec<(String, bool)> = project_state
            .branches
            .keys()
            .map(|name| (name.clone(), name == default_branch))
            .collect();
        // Default branch first, then alphabetical
        branches.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        if branches.is_empty() {
            eprintln!("No branches for project '{project_name}'.");
            if projects.len() == 1 {
                return Ok(());
            }
            continue;
        }

        // Auto-select if only one branch
        let branch_name = if branches.len() == 1 {
            branches[0].0.clone()
        } else {
            let show_back = projects.len() > 1;
            match select_branch(&project_name, &branches, show_back)? {
                Some(name) => name,
                None => continue, // "Back" selected
            }
        };

        // Attach via server
        let request = SocketRequest {
            command: "branch:start".to_string(),
            payload: serde_json::json!({
                "project": project_name,
                "branch": branch_name,
            }),
        };
        return send_and_attach("branch:start", request).await;
    }
}

fn select_project(projects: &[(String, usize, bool)]) -> Result<Option<String>> {
    let items: Vec<String> = projects
        .iter()
        .map(|(name, branches, tmux)| {
            let tmux_label = if *tmux { "running" } else { "stopped" };
            let branch_word = if *branches == 1 { "branch" } else { "branches" };
            format!("{name}  ({branches} {branch_word}, tmux: {tmux_label})")
        })
        .collect();

    let selection = dialoguer::Select::new()
        .with_prompt("Select a project")
        .items(&items)
        .default(0)
        .interact_opt()
        .context("Selection cancelled")?;

    match selection {
        Some(idx) => Ok(Some(projects[idx].0.clone())),
        None => Ok(None),
    }
}

fn select_branch(
    project_name: &str,
    branches: &[(String, bool)],
    show_back: bool,
) -> Result<Option<String>> {
    let mut items: Vec<String> = Vec::new();
    let offset = if show_back {
        items.push("← Back".to_string());
        1
    } else {
        0
    };

    for (name, is_default) in branches {
        if *is_default {
            items.push(format!("{name}  (default)"));
        } else {
            items.push(name.clone());
        }
    }

    let default_idx = offset; // First branch (after Back if present)
    let selection = dialoguer::Select::new()
        .with_prompt(format!("Select a branch in '{project_name}'"))
        .items(&items)
        .default(default_idx)
        .interact_opt()
        .context("Selection cancelled")?;

    match selection {
        Some(idx) if show_back && idx == 0 => Ok(None), // "Back"
        Some(idx) => Ok(Some(branches[idx - offset].0.clone())),
        None => Ok(None), // Ctrl+C / Esc
    }
}

// ---------------------------------------------------------------------------
// Contextual help
// ---------------------------------------------------------------------------

fn is_help_flag(s: &str) -> bool {
    matches!(s, "help" | "--help" | "-h")
}

fn print_project_help(project: &str) {
    println!("Usage: opera {project} <command>");
    println!();
    println!("Commands:");
    println!("  start              Start the project (tmux sessions for all branches)");
    println!("  remove             Remove the project");
    println!("  branch <name>      Create a new branch");
    println!("  branch ls          List branches");
    println!("  prune [--force]    Remove branches merged into default branch");
    println!("  <branch> start     Get attach info for a branch");
    println!("  <branch> remove    Remove a branch");
    println!();
    println!("Examples:");
    println!("  opera {project} start");
    println!("  opera {project} branch my-feature");
    println!("  opera {project} branch ls");
    println!("  opera {project} prune");
}

fn print_branch_subcommand_help(project: &str) {
    println!("Usage: opera {project} branch <command>");
    println!();
    println!("Commands:");
    println!("  <name>    Create a new branch (git worktree + tmux session)");
    println!("  ls        List all branches in the project");
    println!();
    println!("Examples:");
    println!("  opera {project} branch auth-refactor");
    println!("  opera {project} branch ls");
}

fn print_branch_help(project: &str, branch: &str) {
    println!("Usage: opera {project} {branch} <command>");
    println!();
    println!("Commands:");
    println!("  start              Get attach info for this branch");
    println!("  remove [--force]   Remove this branch (worktree + tmux session)");
    println!("  task <name>        Create a task");
    println!("  task ls            List tasks");
    println!("  <task> remove      Remove a task");
    println!("  <task> claude      Spawn Claude on a task");
    println!("  <task> stop        Stop Claude on a task");
    println!();
    println!("Examples:");
    println!("  opera {project} {branch} start");
    println!("  opera {project} {branch} remove --force");
}

fn print_task_help(project: &str, branch: &str) {
    println!("Usage: opera {project} {branch} task <command>");
    println!();
    println!("Commands:");
    println!("  <name>    Create a new task");
    println!("  ls        List all tasks on this branch");
    println!();
    println!("Examples:");
    println!("  opera {project} {branch} task fix-login");
    println!("  opera {project} {branch} task ls");
}

// ---------------------------------------------------------------------------
// Dynamic command routing
// ---------------------------------------------------------------------------

/// Pre-process raw args: extract flags (--force, -y) and return positional args + force bool.
fn extract_flags(raw: &[String]) -> (Vec<String>, bool) {
    let mut positional = Vec::new();
    let mut force = false;
    for arg in raw {
        match arg.as_str() {
            "--force" | "-y" => force = true,
            _ => positional.push(arg.clone()),
        }
    }
    (positional, force)
}

/// Parse raw args as dynamic positional commands.
///
/// Patterns:
///   opera <project> start                    -> project:start
///   opera <project> remove                   -> project:remove
///   opera <project> branch <name>            -> branch:create
///   opera <project> branch ls                -> branch:list
///   opera <project> <branch> start           -> branch:start
///   opera <project> <branch> remove          -> branch:remove
///   opera <project> <branch> task <name>     -> task:create
///   opera <project> <branch> task ls         -> task:list
///   opera <project> <branch> <task> remove   -> task:remove
///   opera <project> <branch> <task> claude   -> claude:spawn
///   opera <project> <branch> <task> stop     -> claude:stop
async fn resolve_dynamic_command(raw_args: &[String]) -> Result<()> {
    let (args, force) = extract_flags(raw_args);

    match args.len() {
        // opera <project>
        1 => {
            print_project_help(&args[0]);
            Ok(())
        }
        2 => {
            let project = &args[0];

            // opera <project> help
            if is_help_flag(&args[1]) {
                print_project_help(project);
                return Ok(());
            }

            match args[1].as_str() {
                "start" => {
                    let request = SocketRequest {
                        command: "project:start".to_string(),
                        payload: serde_json::json!({ "project": project }),
                    };
                    send_and_attach("project:start", request).await
                }
                "remove" => {
                    let request = SocketRequest {
                        command: "project:remove".to_string(),
                        payload: serde_json::json!({ "project": project }),
                    };
                    send_and_print("project:remove", request).await
                }
                "prune" => {
                    let request = SocketRequest {
                        command: "branch:prune".to_string(),
                        payload: serde_json::json!({
                            "project": project,
                            "force": force,
                        }),
                    };
                    send_and_print("branch:prune", request).await
                }
                "branch" => {
                    // opera <project> branch (no further args)
                    print_branch_subcommand_help(project);
                    Ok(())
                }
                _ => {
                    // opera <project> <branch> — show branch help
                    print_branch_help(project, &args[1]);
                    Ok(())
                }
            }
        }
        3 => {            let project = &args[0];
            match args[1].as_str() {
                "branch" => {
                    if is_help_flag(&args[2]) {
                        print_branch_subcommand_help(project);
                        return Ok(());
                    }
                    if args[2] == "ls" {
                        let request = SocketRequest {
                            command: "branch:list".to_string(),
                            payload: serde_json::json!({ "project": project }),
                        };
                        send_and_print("branch:list", request).await
                    } else {
                        let request = SocketRequest {
                            command: "branch:create".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": &args[2],
                            }),
                        };
                        send_and_print("branch:create", request).await
                    }
                }
                _ => {
                    let branch = &args[1];

                    // opera <project> <branch> help
                    if is_help_flag(&args[2]) {
                        print_branch_help(project, branch);
                        return Ok(());
                    }

                    match args[2].as_str() {
                        "start" => {
                            let request = SocketRequest {
                                command: "branch:start".to_string(),
                                payload: serde_json::json!({
                                    "project": project,
                                    "branch": branch,
                                }),
                            };
                            send_and_attach("branch:start", request).await
                        }
                        "remove" => {
                            let request = SocketRequest {
                                command: "branch:remove".to_string(),
                                payload: serde_json::json!({
                                    "project": project,
                                    "branch": branch,
                                    "force": force,
                                }),
                            };
                            send_and_print("branch:remove", request).await
                        }
                        "task" => {
                            // opera <project> <branch> task (no further args)
                            print_task_help(project, branch);
                            Ok(())
                        }
                        _ => {
                            // opera <project> <branch> <task> — show task help
                            print_branch_help(project, branch);
                            Ok(())
                        }
                    }
                }
            }
        }
        4 => {
            let project = &args[0];
            let branch = &args[1];
            match args[2].as_str() {
                "task" => {
                    if is_help_flag(&args[3]) {
                        print_task_help(project, branch);
                        return Ok(());
                    }
                    if args[3] == "ls" {
                        let request = SocketRequest {
                            command: "task:list".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                            }),
                        };
                        send_and_print("task:list", request).await
                    } else {
                        let request = SocketRequest {
                            command: "task:create".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                                "task": &args[3],
                            }),
                        };
                        send_and_print("task:create", request).await
                    }
                }
                _ => {
                    let task = &args[2];
                    match args[3].as_str() {
                        "remove" => {
                            let request = SocketRequest {
                                command: "task:remove".to_string(),
                                payload: serde_json::json!({
                                    "project": project,
                                    "branch": branch,
                                    "task": task,
                                }),
                            };
                            send_and_print("task:remove", request).await
                        }
                        "claude" => {
                            let request = SocketRequest {
                                command: "claude:spawn".to_string(),
                                payload: serde_json::json!({
                                    "project": project,
                                    "branch": branch,
                                    "task": task,
                                }),
                            };
                            send_and_attach("claude:spawn", request).await
                        }
                        "stop" => {
                            let request = SocketRequest {
                                command: "claude:stop".to_string(),
                                payload: serde_json::json!({
                                    "project": project,
                                    "branch": branch,
                                    "task": task,
                                }),
                            };
                            send_and_print("claude:stop", request).await
                        }
                        _ => {
                            anyhow::bail!(
                                "Unknown command: opera {} {} {} {}\nTry `opera --help`",
                                args[0],
                                args[1],
                                args[2],
                                args[3]
                            );
                        }
                    }
                }
            }
        }
        _ => {
            anyhow::bail!("Unknown command: opera {}\nTry `opera --help`", args.join(" "));
        }
    }
}

// ---------------------------------------------------------------------------
// Output formatting
// ---------------------------------------------------------------------------

fn format_response(command: &str, data: &serde_json::Value) -> String {
    match command {
        "project:start" => {
            let project = data["project"].as_str().unwrap_or("?");
            let status = data["status"].as_str().unwrap_or("started");
            let sessions = data["sessions"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let attach = data["attach"].as_str().unwrap_or("");

            let verb = if status == "already_running" {
                "already running"
            } else {
                "Started"
            };

            let session_list = if sessions.len() <= 4 {
                sessions.join(", ")
            } else {
                format!(
                    "{}, ... ({} total)",
                    sessions[..3].join(", "),
                    sessions.len()
                )
            };

            let mut out = format!(
                "{verb} project '{project}' ({} session{}: {session_list})",
                sessions.len(),
                if sessions.len() == 1 { "" } else { "s" },
            );
            if !attach.is_empty() {
                out.push_str(&format!("\n  Attach: {attach}"));
            }
            out
        }
        "branch:create" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let worktree = data["worktreePath"].as_str().unwrap_or("");
            let attach = data["attach"].as_str().unwrap_or("");

            let mut out = format!("Created branch '{branch}' in project '{project}'");
            if !worktree.is_empty() {
                out.push_str(&format!("\n  Worktree: {worktree}"));
            }
            if !attach.is_empty() {
                out.push_str(&format!("\n  Attach:   {attach}"));
            }
            out
        }
        "branch:start" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let attach = data["attach"].as_str().unwrap_or("");

            let mut out = format!("Branch '{branch}' is ready (project '{project}')");
            if !attach.is_empty() {
                out.push_str(&format!("\n  Attach: {attach}"));
            }
            out
        }
        "branch:remove" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            format!("Removed branch '{branch}' from project '{project}'")
        }
        "branch:prune" => {
            let project = data["project"].as_str().unwrap_or("?");
            let pruned = data["pruned"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let errors = data["errors"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            if pruned.is_empty() && errors.is_empty() {
                return format!("No merged branches to prune in project '{project}'");
            }

            let mut out = String::new();
            if !pruned.is_empty() {
                out.push_str(&format!(
                    "Pruned {} branch{} from project '{project}':\n",
                    pruned.len(),
                    if pruned.len() == 1 { "" } else { "es" },
                ));
                for b in &pruned {
                    out.push_str(&format!("  - {b}\n"));
                }
            }
            if !errors.is_empty() {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str("Errors:\n");
                for e in &errors {
                    out.push_str(&format!("  - {e}\n"));
                }
            }
            out.trim_end().to_string()
        }
        "branch:list" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branches = match data["branches"].as_array() {
                Some(arr) => arr,
                None => return format!("No branches found for project '{project}'"),
            };
            if branches.is_empty() {
                return format!("No branches found for project '{project}'");
            }

            // Compute column widths
            let names: Vec<&str> = branches
                .iter()
                .filter_map(|b| b["name"].as_str())
                .collect();
            let statuses: Vec<&str> = branches
                .iter()
                .filter_map(|b| b["status"].as_str())
                .collect();
            let worktrees: Vec<&str> = branches
                .iter()
                .map(|b| b["worktreePath"].as_str().unwrap_or("-"))
                .collect();

            let name_w = names.iter().map(|s| s.len()).max().unwrap_or(4).max(4);
            let status_w = statuses.iter().map(|s| s.len()).max().unwrap_or(6).max(6);

            let mut out = format!(
                "{:<name_w$}  {:<status_w$}  WORKTREE\n",
                "NAME", "STATUS",
            );
            for i in 0..branches.len() {
                let name = names.get(i).unwrap_or(&"?");
                let status = statuses.get(i).unwrap_or(&"?");
                let wt = worktrees.get(i).unwrap_or(&"-");
                out.push_str(&format!(
                    "{:<name_w$}  {:<status_w$}  {}\n",
                    name, status, wt,
                ));
            }
            out.trim_end().to_string()
        }
        "project:init" => {
            let project = data["project"].as_str().unwrap_or("?");
            let root = data["root"].as_str().unwrap_or("?");
            format!("Initialized project '{project}' (root: {root})\n  Start it with: opera {project} start")
        }
        "project:remove" => {
            let project = data["project"].as_str().unwrap_or("?");
            format!("Removed project '{project}'")
        }
        "project:list" => {
            let projects = match data["projects"].as_array() {
                Some(arr) => arr,
                None => return "No projects configured.".to_string(),
            };
            if projects.is_empty() {
                return "No projects configured.".to_string();
            }

            let names: Vec<&str> = projects.iter().filter_map(|p| p["name"].as_str()).collect();
            let statuses: Vec<&str> = projects.iter().filter_map(|p| p["status"].as_str()).collect();
            let branches: Vec<String> = projects
                .iter()
                .map(|p| p["branches"].as_u64().unwrap_or(0).to_string())
                .collect();
            let tmux_vals: Vec<&str> = projects
                .iter()
                .map(|p| if p["tmuxRunning"].as_bool().unwrap_or(false) { "yes" } else { "no" })
                .collect();
            let roots: Vec<&str> = projects.iter().filter_map(|p| p["root"].as_str()).collect();

            let name_w = names.iter().map(|s| s.len()).max().unwrap_or(4).max(4);
            let status_w = statuses.iter().map(|s| s.len()).max().unwrap_or(6).max(6);
            let branch_w = branches.iter().map(|s| s.len()).max().unwrap_or(8).max(8);
            let tmux_w = 4; // "TMUX" / "yes" / "no"

            let mut out = format!(
                "{:<name_w$}  {:<status_w$}  {:<branch_w$}  {:<tmux_w$}  ROOT\n",
                "NAME", "STATUS", "BRANCHES", "TMUX",
            );
            for i in 0..projects.len() {
                let name = names.get(i).unwrap_or(&"?");
                let status = statuses.get(i).unwrap_or(&"?");
                let branch = branches.get(i).map(|s| s.as_str()).unwrap_or("0");
                let tmux = tmux_vals.get(i).unwrap_or(&"no");
                let root = roots.get(i).unwrap_or(&"?");
                out.push_str(&format!(
                    "{:<name_w$}  {:<status_w$}  {:<branch_w$}  {:<tmux_w$}  {}\n",
                    name, status, branch, tmux, root,
                ));
            }
            out.trim_end().to_string()
        }
        "task:create" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let task = data["task"].as_str().unwrap_or("?");
            let attach = data["attach"].as_str().unwrap_or("");

            let mut out = format!("Created task '{task}' in branch '{branch}' (project '{project}')");
            if !attach.is_empty() {
                out.push_str(&format!("\n  Attach: {attach}"));
            }
            out
        }
        "task:remove" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let task = data["task"].as_str().unwrap_or("?");
            format!("Removed task '{task}' from branch '{branch}' (project '{project}')")
        }
        "task:list" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let tasks = match data["tasks"].as_array() {
                Some(arr) => arr,
                None => return format!("No tasks found for branch '{branch}' in project '{project}'"),
            };
            if tasks.is_empty() {
                return format!("No tasks found for branch '{branch}' in project '{project}'");
            }

            let names: Vec<&str> = tasks
                .iter()
                .filter_map(|t| t["name"].as_str())
                .collect();
            let modes: Vec<&str> = tasks
                .iter()
                .map(|t| t["mode"].as_str().unwrap_or("?"))
                .collect();
            let windows: Vec<&str> = tasks
                .iter()
                .map(|t| t["tmuxWindow"].as_str().unwrap_or("-"))
                .collect();

            let name_w = names.iter().map(|s| s.len()).max().unwrap_or(4).max(4);
            let mode_w = modes.iter().map(|s| s.len()).max().unwrap_or(4).max(4);

            let mut out = format!(
                "{:<name_w$}  {:<mode_w$}  WINDOW\n",
                "NAME", "MODE",
            );
            for i in 0..tasks.len() {
                let name = names.get(i).unwrap_or(&"?");
                let mode = modes.get(i).unwrap_or(&"?");
                let window = windows.get(i).unwrap_or(&"-");
                out.push_str(&format!(
                    "{:<name_w$}  {:<mode_w$}  {}\n",
                    name, mode, window,
                ));
            }
            out.trim_end().to_string()
        }
        "claude:spawn" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let task = data["task"].as_str().unwrap_or("?");
            let attach = data["attach"].as_str().unwrap_or("");

            let mut out = format!("Spawned Claude on task '{task}' (branch '{branch}', project '{project}')");
            if !attach.is_empty() {
                out.push_str(&format!("\n  Attach: {attach}"));
            }
            out
        }
        "claude:stop" => {
            let project = data["project"].as_str().unwrap_or("?");
            let branch = data["branch"].as_str().unwrap_or("?");
            let task = data["task"].as_str().unwrap_or("?");
            format!("Stopped Claude on task '{task}' (branch '{branch}', project '{project}')")
        }
        "status:get" => {
            let mut out = String::new();

            // Server info
            let pid = data["server"]["pid"].as_u64().unwrap_or(0);
            let socket = data["server"]["socket"].as_str().unwrap_or("?");
            out.push_str(&format!("Server: running (pid {pid}, socket {socket})\n"));

            // AFK
            let afk = data["afk"].as_bool().unwrap_or(false);
            out.push_str(&format!("AFK: {}\n", if afk { "yes" } else { "no" }));

            // Projects
            let projects = match data["projects"].as_array() {
                Some(arr) => arr,
                None => return format!("{out}\nNo projects configured."),
            };
            if projects.is_empty() {
                out.push_str("\nNo projects configured.");
                return out;
            }

            let mut active = 0usize;
            let mut stopped = 0usize;
            for p in projects {
                if p["status"].as_str() == Some("active") {
                    active += 1;
                } else {
                    stopped += 1;
                }
            }
            let total = projects.len();
            let mut parts = Vec::new();
            if active > 0 {
                parts.push(format!("{active} active"));
            }
            if stopped > 0 {
                parts.push(format!("{stopped} stopped"));
            }
            out.push_str(&format!(
                "\nProjects: {} ({total} total)\n",
                parts.join(", ")
            ));

            for p in projects {
                let name = p["name"].as_str().unwrap_or("?");
                let status = p["status"].as_str().unwrap_or("stopped");
                let tmux_running = p["tmuxRunning"].as_bool().unwrap_or(false);
                let tmux_label = if tmux_running {
                    "tmux: running"
                } else {
                    "tmux: not running"
                };
                out.push_str(&format!("\n  {name} ({status}, {tmux_label})\n"));

                let branches = match p["branches"].as_array() {
                    Some(arr) => arr,
                    None => continue,
                };
                if branches.is_empty() {
                    continue;
                }

                // Compute column widths for alignment
                let names: Vec<&str> = branches
                    .iter()
                    .filter_map(|b| b["name"].as_str())
                    .collect();
                let statuses: Vec<&str> = branches
                    .iter()
                    .filter_map(|b| b["status"].as_str())
                    .collect();
                let task_strs: Vec<String> = branches
                    .iter()
                    .map(|b| {
                        let n = b["tasks"].as_u64().unwrap_or(0);
                        if n == 1 {
                            "1 task".to_string()
                        } else {
                            format!("{n} tasks")
                        }
                    })
                    .collect();

                let name_w = names.iter().map(|s| s.len()).max().unwrap_or(0);
                let status_w = statuses.iter().map(|s| s.len()).max().unwrap_or(0);
                let task_w = task_strs.iter().map(|s| s.len()).max().unwrap_or(0);

                for (i, b) in branches.iter().enumerate() {
                    let bname = names.get(i).unwrap_or(&"?");
                    let bstatus = statuses.get(i).unwrap_or(&"?");
                    let btasks = task_strs.get(i).map(|s| s.as_str()).unwrap_or("0 tasks");
                    let wt = b["worktreePath"].as_str().unwrap_or("-");
                    out.push_str(&format!(
                        "    {:<name_w$}  {:<status_w$}  {:<task_w$}  {}\n",
                        bname, bstatus, btasks, wt,
                    ));
                }
            }

            out.trim_end().to_string()
        }
        "afk:enter" => {
            let projects = data["projects"].as_array();
            let mut out = String::from("\x1b[1mAFK mode enabled\x1b[0m — Telegram bot is now your remote interface.\n\n");

            let mut linked_count = 0usize;
            let mut pending_links: Vec<(String, String)> = Vec::new();
            let mut error_count = 0usize;

            if let Some(projects) = projects {
                for p in projects {
                    let name = p["project"].as_str().unwrap_or("?");
                    let status = p["status"].as_str().unwrap_or("unknown");
                    match status {
                        "active" => {
                            linked_count += 1;
                            let synced = p["branchesSynced"].as_u64().unwrap_or(0);
                            if synced > 0 {
                                out.push_str(&format!(
                                    "  \x1b[32m✓\x1b[0m \x1b[1m{name}\x1b[0m — linked, {synced} branch{} synced as forum topic{}\n",
                                    if synced == 1 { "" } else { "es" },
                                    if synced == 1 { "" } else { "s" },
                                ));
                            } else {
                                out.push_str(&format!("  \x1b[32m✓\x1b[0m \x1b[1m{name}\x1b[0m — linked\n"));
                            }
                        }
                        "pending_group" => {
                            let link = p["deepLink"]
                                .as_str()
                                .or_else(|| p["deepLink"].as_str())
                                .unwrap_or("")
                                .to_string();
                            out.push_str(&format!("  \x1b[33m⏳\x1b[0m \x1b[1m{name}\x1b[0m — waiting for Telegram group\n"));
                            if !link.is_empty() {
                                pending_links.push((name.to_string(), link));
                            }
                        }
                        "error" => {
                            error_count += 1;
                            let err = p["error"].as_str().unwrap_or("unknown error");
                            out.push_str(&format!("  \x1b[31m✗\x1b[0m \x1b[1m{name}\x1b[0m — {err}\n"));
                        }
                        _ => {
                            out.push_str(&format!("  \x1b[90m?\x1b[0m \x1b[1m{name}\x1b[0m — {status}\n"));
                        }
                    }
                }
            }

            // Show setup instructions for pending projects
            if !pending_links.is_empty() {
                out.push('\n');
                out.push_str("\x1b[1;33mSetup needed:\x1b[0m\n");
                out.push_str("Each project needs a Telegram group with \x1b[1mTopics enabled\x1b[0m.\n\n");
                out.push_str("\x1b[1mBefore clicking the link:\x1b[0m\n");
                out.push_str("  1. Open Telegram and create a group (or use an existing one)\n");
                out.push_str("  2. Go to Group Settings → Topics → switch \x1b[1mON\x1b[0m\n");
                out.push_str("     (This turns the group into a forum with threads per branch)\n\n");
                out.push_str("\x1b[1mThen click the link below:\x1b[0m\n");
                out.push_str("  It will open Telegram and ask you to select a group.\n");
                out.push_str("  Pick the group you prepared — the bot joins automatically and links the project.\n\n");
                for (name, link) in &pending_links {
                    out.push_str(&format!("  \x1b[1m{name}\x1b[0m → \x1b[4m{link}\x1b[0m\n"));
                }
                out.push_str("\nYour branches have already been sent to the bot and will sync automatically once the group is linked.\n");
            }

            // Summary
            if linked_count > 0 && pending_links.is_empty() && error_count == 0 {
                out.push_str("\nAll projects synced. Use Telegram to manage tasks remotely.\n");
                out.push_str("Run \x1b[1mopera atk\x1b[0m when you're back.\n");
            }

            out.trim_end().to_string()
        }
        "atk:enter" => {
            "\x1b[1mBack at keyboard.\x1b[0m AFK mode disabled, local workflow resumed.\nRun \x1b[1mopera status\x1b[0m to see current state.".to_string()
        }
        // Fallback: pretty-printed JSON for unknown/future commands
        _ => serde_json::to_string_pretty(data).unwrap_or_else(|_| format!("{data}")),
    }
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

/// Ensure the opera-server is running. If the socket is not connectable,
/// spawn opera-server as a detached background process and wait for it.
fn ensure_server_running(socket_path: &Path) -> Result<()> {
    // Quick check: try connecting
    if std::os::unix::net::UnixStream::connect(socket_path).is_ok() {
        return Ok(());
    }

    eprintln!("Starting opera-server...");

    // Find the server binary next to our own executable
    let server_bin = std::env::current_exe()?
        .parent()
        .context("No parent dir for executable")?
        .join("opera-server");

    std::process::Command::new(&server_bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("Failed to start opera-server at {}", server_bin.display()))?;

    // Poll until server is ready (max ~3s)
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if std::os::unix::net::UnixStream::connect(socket_path).is_ok() {
            return Ok(());
        }
    }

    anyhow::bail!("opera-server started but socket not ready after 3s")
}

fn socket_path() -> Result<PathBuf> {
    let cfg = config::load_config().context("Failed to load config")?;
    Ok(PathBuf::from(&cfg.socket_dir).join("opera.sock"))
}

async fn send_and_print(command: &str, request: SocketRequest) -> Result<()> {
    let path = socket_path().map_err(|e| {
        eprintln!("Config error: {e:#}");
        e
    })?;

    ensure_server_running(&path)?;

    let response = send_command(&path, &request).await.map_err(|e| {
        eprintln!("Connection to opera-server lost.");
        e
    })?;

    if response.ok {
        if let Some(data) = &response.data {
            println!("{}", format_response(command, data));
        }
    } else {
        let msg = response.error.as_deref().unwrap_or("Unknown server error");
        eprintln!("Server error: {msg}");
        std::process::exit(3);
    }

    Ok(())
}

/// Like send_and_print, but execs into tmux attach after a successful response.
async fn send_and_attach(command: &str, request: SocketRequest) -> Result<()> {
    let path = socket_path().map_err(|e| {
        eprintln!("Config error: {e:#}");
        e
    })?;

    ensure_server_running(&path)?;

    let response = send_command(&path, &request).await.map_err(|e| {
        eprintln!("Connection to opera-server lost.");
        e
    })?;

    if !response.ok {
        let msg = response.error.as_deref().unwrap_or("Unknown server error");
        eprintln!("Server error: {msg}");
        std::process::exit(3);
    }

    if let Some(data) = &response.data {
        println!("{}", format_response(command, data));

        if let Some(attach_cmd) = data["attach"].as_str() {
            attach_or_switch(attach_cmd);
        }
    }

    Ok(())
}

/// Attach to (or switch to) the tmux target described by an Opera `attach` command
/// of the form `tmux -L <socket> attach [-t <target>]`.
///
/// Works whether or not we're already inside tmux:
/// - Outside tmux: exec the attach (replaces this process), as before.
/// - Inside tmux on the SAME project server: `switch-client` in place — no nested tmux.
/// - Inside tmux on a DIFFERENT server: exec the attach with `$TMUX`/`$TMUX_SOCKET`
///   cleared so tmux doesn't refuse with "sessions should be nested with care". This
///   opens a nested client; detach it (prefix + d) to return to the outer session.
fn attach_or_switch(attach_cmd: &str) {
    let parts: Vec<&str> = attach_cmd.split_whitespace().collect();
    if parts.is_empty() {
        return;
    }

    // Pull `-L <socket>` and optional `-t <target>` out of the attach command.
    let arg_after = |flag: &str| -> Option<&str> {
        parts
            .iter()
            .position(|p| *p == flag)
            .and_then(|i| parts.get(i + 1))
            .copied()
    };
    let target_socket = arg_after("-L");
    let target = arg_after("-t");

    // If inside tmux, which socket are we on? $TMUX = "<socket-path>,<pid>,<session-id>".
    let current_socket = std::env::var("TMUX")
        .ok()
        .filter(|s| !s.is_empty())
        .and_then(|t| {
            let path = t.split(',').next()?;
            Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        });

    // Inside tmux on the same server → switch the current client in place.
    if let (Some(cur), Some(sock)) = (current_socket.as_deref(), target_socket) {
        if cur == sock {
            if let Some(tgt) = target {
                let session = tgt.split(':').next().unwrap_or(tgt);
                let mut cmd = std::process::Command::new("tmux");
                cmd.args(["-L", sock, "switch-client", "-t", session]);
                // Target named a window (session:window) — select it too.
                if tgt.contains(':') {
                    cmd.args([";", "select-window", "-t", tgt]);
                }
                let err = cmd.exec();
                eprintln!("Failed to switch tmux client: {err}");
                std::process::exit(4);
            }
            // Already on this project's server with no specific target — nothing to do.
            return;
        }
    }

    // Not inside tmux, or attaching to a different server: exec the attach.
    let mut cmd = std::process::Command::new(parts[0]);
    cmd.args(&parts[1..]);
    if current_socket.is_some() {
        // Different server: clear TMUX so tmux doesn't refuse to nest.
        cmd.env_remove("TMUX").env_remove("TMUX_SOCKET");
        if let Some(sock) = target_socket {
            eprintln!(
                "(nested tmux: attaching to {sock} inside your current session — detach with prefix + d to return)"
            );
        }
    }
    let err = cmd.exec();
    eprintln!("Failed to attach: {err}");
    std::process::exit(4);
}
