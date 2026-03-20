use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;

use crate::config::{self, ClaudePermissions, LogLevel, OperaConfig, ProjectConfig, WindowConfig, WindowEntry};

pub struct ProjectAnswers {
    pub name: String,
    pub root: String,
    pub default_branch: String,
    pub windows: Vec<WindowEntry>,
    pub env_files: Vec<String>,
    pub claude_mode: ClaudePermissions,
}

/// `opera init` — first-time setup. Writes opera.json directly.
pub fn run_init_wizard() -> Result<()> {
    let config_path = config::config_path()?;
    if config_path.exists() {
        println!("Config already exists at {}", config_path.display());
        println!("  To add another project, run: opera project init");
        return Ok(());
    }

    println!("Welcome to Opera! Let's set up your first project.\n");

    let answers = prompt_project_details()?;

    let mut projects = HashMap::new();
    projects.insert(
        answers.name.clone(),
        ProjectConfig {
            root: answers.root.clone(),
            default_branch: answers.default_branch.clone(),
            windows: answers.windows.clone(),
            env_files: answers.env_files.clone(),
            setup_command: None,
            claude_mode: answers.claude_mode,
        },
    );

    let opera_config = OperaConfig {
        projects,
        socket_dir: "~/.local/share/opera".to_string(),
        bot_socket: "~/.local/share/opera/bot.sock".to_string(),
        telegram: None,
        log_level: LogLevel::Info,
    };

    config::write_config(&opera_config)?;

    // Ensure data directory exists
    let data_dir = dirs::home_dir()
        .context("Could not determine home directory")?
        .join(".local/share/opera");
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("Failed to create data dir {}", data_dir.display()))?;

    print_summary(&answers, &config_path);

    Ok(())
}

/// `opera project init` — collect prompts, return answers for the caller to send to the server.
pub fn run_project_init_wizard() -> Result<ProjectAnswers> {
    println!("Add a new project to Opera.\n");
    prompt_project_details()
}

fn section_header(title: &str) {
    println!();
    println!("\x1b[1m── {} {}\x1b[0m", title, "─".repeat(48 - title.len()));
}

fn print_summary(answers: &ProjectAnswers, config_path: &Path) {
    let window_display: Vec<String> = answers.windows.iter().map(|w| {
        match w.command() {
            Some(cmd) => format!("{} ({})", w.name(), cmd),
            None => w.name().to_string(),
        }
    }).collect();

    println!();
    println!("\x1b[1;32m+\x1b[0m Config written to {}", config_path.display());
    println!();
    println!("  \x1b[1mProject:\x1b[0m        {}", answers.name);
    println!("  \x1b[1mRoot:\x1b[0m           {}", answers.root);
    println!("  \x1b[1mDefault branch:\x1b[0m {}", answers.default_branch);
    println!("  \x1b[1mWindows:\x1b[0m        {}", window_display.join(", "));
    if !answers.env_files.is_empty() {
        println!("  \x1b[1mEnv files:\x1b[0m      {}", answers.env_files.join(", "));
    }
    println!("  \x1b[1mClaude mode:\x1b[0m    {}", match answers.claude_mode {
        ClaudePermissions::Auto => "auto (--dangerously-skip-permissions)",
        ClaudePermissions::Interactive => "interactive",
    });
    println!();
    println!("  Next steps:");
    println!("    \x1b[36mopera {} start\x1b[0m       Start the project", answers.name);
    println!("    \x1b[36mopera project init\x1b[0m      Add another project");
}

const DEFAULT_WINDOW_NAMES: &[&str] = &["claude", "editor", "shell"];

fn prompt_project_details() -> Result<ProjectAnswers> {
    // ── Project ──
    section_header("Project");

    let default_root = detect_default_root();
    println!("  The project root is the top-level directory of your git repo.");
    println!("  Detected: \x1b[36m{}\x1b[0m", default_root);
    println!("  Press Enter to use this path, or type a different absolute path.");
    println!();

    let root: String = dialoguer::Input::new()
        .with_prompt("  Project root")
        .default(default_root.clone())
        .validate_with(|input: &String| -> Result<(), String> {
            let path = Path::new(input);
            if !path.exists() {
                return Err(format!("Directory does not exist: {input}"));
            }
            if !path.is_dir() {
                return Err(format!("Not a directory: {input}"));
            }
            Ok(())
        })
        .interact_text()
        .context("Prompt cancelled")?;

    let default_name = slugify_dir_name(&root);
    let name: String = dialoguer::Input::new()
        .with_prompt("  Project name")
        .default(default_name)
        .validate_with(|input: &String| -> Result<(), String> {
            if input.is_empty() {
                return Err("Name cannot be empty".to_string());
            }
            if !input.chars().next().unwrap().is_alphanumeric() {
                return Err("Must start with an alphanumeric character".to_string());
            }
            if !input
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                return Err(
                    "Must contain only alphanumeric characters, hyphens, or underscores"
                        .to_string(),
                );
            }
            Ok(())
        })
        .interact_text()
        .context("Prompt cancelled")?;

    let default_branch_name = detect_default_branch(&root);
    let default_branch: String = dialoguer::Input::new()
        .with_prompt("  Default branch")
        .default(default_branch_name)
        .validate_with(|input: &String| -> Result<(), String> {
            if input.trim().is_empty() {
                return Err("Branch name cannot be empty".to_string());
            }
            Ok(())
        })
        .interact_text()
        .context("Prompt cancelled")?;

    // ── tmux Windows ──
    section_header("tmux Windows");
    let default_win_display = DEFAULT_WINDOW_NAMES.join(", ");
    println!("  Each branch gets a tmux session with these windows.");
    println!("  Default: {default_win_display}");
    println!();

    let use_defaults = dialoguer::Confirm::new()
        .with_prompt("  Use default windows?")
        .default(true)
        .interact()
        .context("Prompt cancelled")?;

    let windows = if use_defaults {
        vec![
            WindowEntry::Config(WindowConfig { name: "claude".to_string(), command: Some("claude".to_string()) }),
            WindowEntry::Config(WindowConfig { name: "editor".to_string(), command: Some("${EDITOR:-vim} .".to_string()) }),
            WindowEntry::Simple("shell".to_string()),
        ]
    } else {
        println!();
        let windows_input: String = dialoguer::Input::new()
            .with_prompt("  Windows (comma-separated)")
            .default(default_win_display.clone())
            .validate_with(|input: &String| -> Result<(), String> {
                let parsed: Vec<&str> = input.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                if parsed.is_empty() {
                    return Err("At least one window name is required".to_string());
                }
                Ok(())
            })
            .interact_text()
            .context("Prompt cancelled")?;

        let window_names: Vec<String> = windows_input
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let mut entries: Vec<WindowEntry> = Vec::new();
        for wn in &window_names {
            let cmd: String = dialoguer::Input::new()
                .with_prompt(format!("  Command for '{}' (Enter to skip)", wn))
                .default(String::new())
                .allow_empty(true)
                .interact_text()
                .context("Prompt cancelled")?;

            if cmd.trim().is_empty() {
                entries.push(WindowEntry::Simple(wn.clone()));
            } else {
                entries.push(WindowEntry::Config(WindowConfig {
                    name: wn.clone(),
                    command: Some(cmd.trim().to_string()),
                }));
            }
        }
        entries
    };

    // ── Environment ──
    section_header("Environment");
    println!("  .env files to copy into new worktrees (relative to project root).");
    println!();

    let env_input: String = dialoguer::Input::new()
        .with_prompt("  Env files (comma-separated, Enter to skip)")
        .default(String::new())
        .allow_empty(true)
        .interact_text()
        .context("Prompt cancelled")?;

    let env_files: Vec<String> = env_input
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // ── Claude ──
    section_header("Claude");
    println!("  How should Claude Code run in this project?");
    println!();

    let claude_mode_options = &[
        "interactive — Claude asks before taking actions",
        "auto — Claude runs with --dangerously-skip-permissions",
    ];
    let claude_mode_index = dialoguer::Select::new()
        .with_prompt("  Permissions mode")
        .items(claude_mode_options)
        .default(0)
        .interact()
        .context("Prompt cancelled")?;

    let claude_mode = if claude_mode_index == 1 {
        ClaudePermissions::Auto
    } else {
        ClaudePermissions::Interactive
    };

    Ok(ProjectAnswers {
        name,
        root,
        default_branch,
        windows,
        env_files,
        claude_mode,
    })
}

/// Detect the git repo root for CWD, falling back to CWD itself.
fn detect_default_root() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .and_then(|out| {
            if out.status.success() {
                String::from_utf8(out.stdout)
                    .ok()
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".to_string())
        })
}

/// Detect the default branch for a repo at the given root.
/// Tries origin/HEAD, then current branch, falls back to "main".
fn detect_default_branch(repo_root: &str) -> String {
    // Try origin/HEAD
    if let Some(branch) = std::process::Command::new("git")
        .args(["symbolic-ref", "refs/remotes/origin/HEAD"])
        .current_dir(repo_root)
        .output()
        .ok()
        .and_then(|out| {
            if out.status.success() {
                String::from_utf8(out.stdout).ok().map(|s| {
                    s.trim()
                        .strip_prefix("refs/remotes/origin/")
                        .unwrap_or(s.trim())
                        .to_string()
                })
            } else {
                None
            }
        })
    {
        if !branch.is_empty() {
            return branch;
        }
    }

    // Try current branch
    if let Some(branch) = std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(repo_root)
        .output()
        .ok()
        .and_then(|out| {
            if out.status.success() {
                String::from_utf8(out.stdout)
                    .ok()
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        })
    {
        if !branch.is_empty() && branch != "HEAD" {
            return branch;
        }
    }

    "main".to_string()
}

/// Convert a directory path to a slug suitable for a project name.
fn slugify_dir_name(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string());

    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();

    // Ensure it starts with alphanumeric
    let slug = slug.trim_start_matches(|c: char| !c.is_alphanumeric()).to_string();
    if slug.is_empty() {
        "project".to_string()
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_simple_name() {
        assert_eq!(slugify_dir_name("/home/user/my-app"), "my-app");
    }

    #[test]
    fn slugify_with_dots() {
        assert_eq!(slugify_dir_name("/home/user/my.app.rs"), "my-app-rs");
    }

    #[test]
    fn slugify_uppercase() {
        assert_eq!(slugify_dir_name("/home/user/MyApp"), "myapp");
    }

    #[test]
    fn slugify_leading_special() {
        assert_eq!(slugify_dir_name("/home/user/--app"), "app");
    }

    #[test]
    fn slugify_all_special() {
        assert_eq!(slugify_dir_name("/home/user/---"), "project");
    }
}
