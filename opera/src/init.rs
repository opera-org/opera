use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;

use crate::config::{self, LogLevel, OperaConfig, ProjectConfig, WindowConfig, WindowEntry};

pub struct ProjectAnswers {
    pub name: String,
    pub root: String,
    pub default_branch: String,
    pub windows: Vec<WindowEntry>,
    pub env_files: Vec<String>,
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
        },
    );

    let opera_config = OperaConfig {
        projects,
        socket_dir: "~/.local/share/opera".to_string(),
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

    println!("\nConfig written to {}\n", config_path.display());
    println!("Project '{}' configured:", answers.name);
    println!("  Root:           {}", answers.root);
    println!("  Default branch: {}", answers.default_branch);
    let window_display: Vec<String> = answers.windows.iter().map(|w| {
        match w.command() {
            Some(cmd) => format!("{} ({})", w.name(), cmd),
            None => w.name().to_string(),
        }
    }).collect();
    println!(
        "  Windows:        {}",
        window_display.join(", ")
    );
    if !answers.env_files.is_empty() {
        println!("  Env files:      {}", answers.env_files.join(", "));
    }
    println!();
    println!("Next steps:");
    println!("  opera {} start         Start the project", answers.name);
    println!("  opera project init        Add another project");

    Ok(())
}

/// `opera project init` — collect prompts, return answers for the caller to send to the server.
pub fn run_project_init_wizard() -> Result<ProjectAnswers> {
    println!("Add a new project to Opera.\n");
    prompt_project_details()
}

fn prompt_project_details() -> Result<ProjectAnswers> {
    let default_root = detect_default_root();
    let root: String = dialoguer::Input::new()
        .with_prompt("Project root directory")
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
        .with_prompt("Project name")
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
        .with_prompt("Default branch")
        .default(default_branch_name)
        .validate_with(|input: &String| -> Result<(), String> {
            if input.trim().is_empty() {
                return Err("Branch name cannot be empty".to_string());
            }
            Ok(())
        })
        .interact_text()
        .context("Prompt cancelled")?;

    let windows_input: String = dialoguer::Input::new()
        .with_prompt("tmux windows (comma-separated)")
        .default("editor".to_string())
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

    let mut windows: Vec<WindowEntry> = Vec::new();
    for name in &window_names {
        let cmd: String = dialoguer::Input::new()
            .with_prompt(format!("Command for '{}' (optional, Enter to skip)", name))
            .default(String::new())
            .allow_empty(true)
            .interact_text()
            .context("Prompt cancelled")?;

        if cmd.trim().is_empty() {
            windows.push(WindowEntry::Simple(name.clone()));
        } else {
            windows.push(WindowEntry::Config(WindowConfig {
                name: name.clone(),
                command: Some(cmd.trim().to_string()),
            }));
        }
    }

    let env_input: String = dialoguer::Input::new()
        .with_prompt("Env files (comma-separated, optional)")
        .default(String::new())
        .allow_empty(true)
        .interact_text()
        .context("Prompt cancelled")?;

    let env_files: Vec<String> = env_input
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    Ok(ProjectAnswers {
        name,
        root,
        default_branch,
        windows,
        env_files,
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
