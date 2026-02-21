use crate::config;
use crate::state;

pub const ZSH_SCRIPT: &str = include_str!("completions/opera.zsh");
pub const BASH_SCRIPT: &str = include_str!("completions/opera.bash");

/// Handle `opera __complete <subcommand> [args...]`.
/// Prints candidates to stdout, one per line. All errors are silently swallowed.
pub fn handle_complete(args: &[String]) {
    let _ = try_complete(args);
}

fn try_complete(args: &[String]) -> Option<()> {
    let subcmd = args.first()?.as_str();
    match subcmd {
        "projects" => {
            let cfg = config::load_config().ok()?;
            let mut names: Vec<&String> = cfg.projects.keys().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
        }
        "branches" => {
            let project = args.get(1)?;
            let cfg = config::load_config().ok()?;
            // Verify project exists in config
            cfg.projects.get(project.as_str())?;
            let opera_state = state::load_state(&cfg).ok()?;
            let project_state = opera_state.projects.get(project.as_str())?;
            let mut names: Vec<&String> = project_state.branches.keys().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
        }
        "tasks" => {
            let project = args.get(1)?;
            let branch = args.get(2)?;
            let cfg = config::load_config().ok()?;
            cfg.projects.get(project.as_str())?;
            let opera_state = state::load_state(&cfg).ok()?;
            let project_state = opera_state.projects.get(project.as_str())?;
            let branch_state = project_state.branches.get(branch.as_str())?;
            let mut names: Vec<&String> = branch_state.tasks.keys().collect();
            names.sort();
            for name in names {
                println!("{name}");
            }
        }
        _ => {}
    }
    Some(())
}
