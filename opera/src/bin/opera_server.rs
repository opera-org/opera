use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

use opera_lib::config;
use opera_lib::socket;
use opera_lib::state::{self, AppState};

#[tokio::main]
async fn main() -> Result<()> {
    eprintln!("opera-server starting...");

    // 1. Load config
    let cfg = config::load_config().context("Failed to load config")?;
    eprintln!("Config loaded from {:?}", config::config_path()?);

    // 2. Build app state (loads or initializes state.json)
    let app_state = state::build_app_state(cfg.clone())
        .context("Failed to initialize app state")?;

    // 3. Config file watcher
    spawn_config_watcher(app_state.clone());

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

fn spawn_config_watcher(app_state: Arc<Mutex<AppState>>) {
    use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

    let config_path = match config::config_path() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Warning: could not determine config path for watcher: {e}");
            return;
        }
    };

    let watch_dir = match config_path.parent() {
        Some(p) => p.to_path_buf(),
        None => {
            eprintln!("Warning: config path has no parent directory");
            return;
        }
    };

    let config_filename = config_path.file_name().map(|f| f.to_os_string());

    let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(16);

    // Spawn the notify watcher on a blocking thread
    std::thread::spawn(move || {
        let tx_clone = tx.clone();
        let config_filename_clone = config_filename.clone();

        let mut watcher = match RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    match event.kind {
                        EventKind::Modify(_) | EventKind::Create(_) => {
                            // Check if the event is for our config file
                            let is_config = event.paths.iter().any(|p| {
                                p.file_name() == config_filename_clone.as_deref()
                            });
                            if is_config {
                                let _ = tx_clone.blocking_send(());
                            }
                        }
                        _ => {}
                    }
                }
            },
            notify::Config::default(),
        ) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("Warning: failed to create config watcher: {e}");
                return;
            }
        };

        if let Err(e) = watcher.watch(&watch_dir, RecursiveMode::NonRecursive) {
            eprintln!("Warning: failed to watch config directory: {e}");
            return;
        }

        eprintln!("Config watcher active for {}", watch_dir.display());

        // Keep the watcher alive
        loop {
            std::thread::park();
        }
    });

    // Spawn tokio task to handle debounced reloads
    tokio::spawn(async move {
        loop {
            // Wait for a notification
            if rx.recv().await.is_none() {
                break;
            }

            // Debounce: wait 500ms and drain any additional notifications
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
            while rx.try_recv().is_ok() {}

            // Reload config
            match config::reload_config() {
                Ok(new_config) => {
                    let mut app = app_state.lock().await;
                    let project_count = new_config.projects.len();
                    app.config = new_config;
                    eprintln!("Config reloaded ({project_count} projects)");
                }
                Err(e) => {
                    eprintln!("Config reload failed (keeping old config): {e:#}");
                }
            }
        }
    });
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
