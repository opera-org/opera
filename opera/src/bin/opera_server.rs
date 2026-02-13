use anyhow::{Context, Result};
use std::path::PathBuf;

use opera_lib::config;
use opera_lib::socket;
use opera_lib::state;

#[tokio::main]
async fn main() -> Result<()> {
    eprintln!("opera-server starting...");

    // 1. Load config
    let cfg = config::load_config().context("Failed to load config")?;
    eprintln!("Config loaded from {:?}", config::config_path()?);

    // 2. Build app state (loads or initializes state.json)
    let app_state = state::build_app_state(cfg.clone())
        .context("Failed to initialize app state")?;

    // 3. Config file watcher (not yet implemented)
    eprintln!("Note: config file watcher not yet implemented");

    // 4. Socket path
    let socket_path = PathBuf::from(&cfg.socket_dir).join("opera.sock");

    // 5. Run server with graceful shutdown
    tokio::select! {
        result = socket::start_server(&socket_path, app_state.clone()) => {
            if let Err(e) = result {
                eprintln!("Server error: {e:#}");
            }
        }
        _ = shutdown_signal() => {
            eprintln!("\nShutting down...");
        }
    }

    // 6. Persist final state
    {
        let locked = app_state.lock().await;
        if let Err(e) = locked.persist() {
            eprintln!("Warning: failed to persist state on shutdown: {e:#}");
        } else {
            eprintln!("State persisted.");
        }
    }

    // 7. Clean up socket file
    if socket_path.exists() {
        let _ = std::fs::remove_file(&socket_path);
        eprintln!("Socket removed.");
    }

    eprintln!("opera-server stopped.");
    Ok(())
}

async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};

    let mut sigterm = signal(SignalKind::terminate()).expect("Failed to install SIGTERM handler");
    let mut sigint = signal(SignalKind::interrupt()).expect("Failed to install SIGINT handler");

    tokio::select! {
        _ = sigterm.recv() => {}
        _ = sigint.recv() => {}
    }
}
