use anyhow::{Context, Result};
use std::process::Command;

pub fn send_notification(title: &str, message: &str) -> Result<()> {
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        message.replace('"', "\\\""),
        title.replace('"', "\\\""),
    );

    Command::new("osascript")
        .args(["-e", &script])
        .status()
        .context("Failed to run osascript for notification")?;

    Ok(())
}
