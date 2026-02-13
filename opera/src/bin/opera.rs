use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

use opera_lib::config;
use opera_lib::socket::{send_command, SocketRequest};

#[derive(Parser)]
#[command(name = "opera", about = "Development workflow orchestrator")]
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
    /// Enter AFK mode
    Afk,
    /// Return from AFK mode
    Atk,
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

async fn handle_static_command(cmd: StaticCommand) -> Result<()> {
    match cmd {
        StaticCommand::Init => {
            todo!("Interactive project init — prompt for name, root, etc.")
        }
        StaticCommand::Ls => {
            let request = SocketRequest {
                command: "project:list".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print(request).await
        }
        StaticCommand::Afk => {
            let request = SocketRequest {
                command: "afk:enter".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print(request).await
        }
        StaticCommand::Atk => {
            let request = SocketRequest {
                command: "atk:enter".to_string(),
                payload: serde_json::json!({}),
            };
            send_and_print(request).await
        }
        StaticCommand::Project { action } => match action {
            ProjectAction::Init => {
                todo!("Interactive project init via `opera project init`")
            }
            ProjectAction::Remove { name } => {
                let request = SocketRequest {
                    command: "project:remove".to_string(),
                    payload: serde_json::json!({ "project": name }),
                };
                send_and_print(request).await
            }
        },
    }
}

/// Parse raw args as dynamic positional commands.
///
/// Patterns:
///   opera <project> start                    → project:start
///   opera <project> remove                   → project:remove
///   opera <project> branch <name>            → branch:create
///   opera <project> branch ls                → branch:list
///   opera <project> <branch> start           → branch:start
///   opera <project> <branch> remove          → branch:remove
///   opera <project> <branch> task <name>     → task:create
///   opera <project> <branch> task ls         → task:list
///   opera <project> <branch> <task> remove   → task:remove
///   opera <project> <branch> <task> claude   → claude:spawn
///   opera <project> <branch> <task> stop     → claude:stop
async fn resolve_dynamic_command(args: &[String]) -> Result<()> {
    let request = match args.len() {
        2 => {
            let project = &args[0];
            match args[1].as_str() {
                "start" => SocketRequest {
                    command: "project:start".to_string(),
                    payload: serde_json::json!({ "project": project }),
                },
                "remove" => SocketRequest {
                    command: "project:remove".to_string(),
                    payload: serde_json::json!({ "project": project }),
                },
                _ => {
                    anyhow::bail!(
                        "Unknown command: opera {} {}\nTry `opera --help`",
                        args[0],
                        args[1]
                    );
                }
            }
        }
        3 => {
            let project = &args[0];
            match args[1].as_str() {
                "branch" => {
                    if args[2] == "ls" {
                        SocketRequest {
                            command: "branch:list".to_string(),
                            payload: serde_json::json!({ "project": project }),
                        }
                    } else {
                        SocketRequest {
                            command: "branch:create".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": &args[2],
                            }),
                        }
                    }
                }
                _ => {
                    let branch = &args[1];
                    match args[2].as_str() {
                        "start" => SocketRequest {
                            command: "branch:start".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                            }),
                        },
                        "remove" => SocketRequest {
                            command: "branch:remove".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                            }),
                        },
                        _ => {
                            anyhow::bail!(
                                "Unknown command: opera {} {} {}\nTry `opera --help`",
                                args[0],
                                args[1],
                                args[2]
                            );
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
                    if args[3] == "ls" {
                        SocketRequest {
                            command: "task:list".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                            }),
                        }
                    } else {
                        SocketRequest {
                            command: "task:create".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                                "task": &args[3],
                            }),
                        }
                    }
                }
                _ => {
                    let task = &args[2];
                    match args[3].as_str() {
                        "remove" => SocketRequest {
                            command: "task:remove".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                                "task": task,
                            }),
                        },
                        "claude" => SocketRequest {
                            command: "claude:spawn".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                                "task": task,
                            }),
                        },
                        "stop" => SocketRequest {
                            command: "claude:stop".to_string(),
                            payload: serde_json::json!({
                                "project": project,
                                "branch": branch,
                                "task": task,
                            }),
                        },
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
    };

    send_and_print(request).await
}

fn socket_path() -> Result<PathBuf> {
    let cfg = config::load_config().context("Failed to load config")?;
    Ok(PathBuf::from(&cfg.socket_dir).join("opera.sock"))
}

async fn send_and_print(request: SocketRequest) -> Result<()> {
    let path = socket_path().map_err(|e| {
        eprintln!("Config error: {e:#}");
        e
    })?;

    let response = send_command(&path, &request).await.map_err(|e| {
        eprintln!("Could not connect to opera-server. Is it running?");
        eprintln!("  Start it with: opera-server");
        e
    })?;

    if response.ok {
        if let Some(data) = &response.data {
            println!("{}", serde_json::to_string_pretty(data)?);
        }
    } else {
        let msg = response.error.as_deref().unwrap_or("Unknown server error");
        eprintln!("Server error: {msg}");
        std::process::exit(3);
    }

    Ok(())
}
