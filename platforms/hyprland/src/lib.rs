//! All Hyprland process calls and wire formats stay here.
use sidepixel_display::Display;
use std::{io, process::Command};

const OUTPUT: &str = "SIDEPIXEL-1";
pub struct Hyprland;

fn run(args: &[&str]) -> io::Result<String> {
    let result = Command::new("hyprctl")
        .args(args)
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("Cannot run hyprctl: {e}")))?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "hyprctl failed: {} {}",
            stdout.trim(),
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(stdout.trim().to_owned())
}

fn change(args: &[&str]) -> io::Result<()> {
    let response = run(args)?;
    if response != "ok" {
        return Err(io::Error::other(format!(
            "Hyprland rejected display change: {response}"
        )));
    }
    Ok(())
}

fn contains_output(json: &str) -> io::Result<bool> {
    #[derive(serde::Deserialize)]
    struct Monitor {
        name: String,
    }
    let monitors: Vec<Monitor> = serde_json::from_str(json)?;
    Ok(monitors.iter().any(|m| m.name == OUTPUT))
}

impl Display for Hyprland {
    fn is_active(&self) -> io::Result<bool> {
        contains_output(&run(&["-j", "monitors", "all"])?)
    }
    fn create(&self) -> io::Result<()> {
        change(&["output", "create", "headless", OUTPUT])
    }
    fn remove(&self) -> io::Result<()> {
        change(&["output", "remove", OUTPUT])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_only_reserved_name() {
        assert!(!contains_output(r#"[{"name":"HDMI-A-1"},{"name":"SIDEPIXEL-1-other"}]"#).unwrap());
        assert!(contains_output(r#"[{"name":"SIDEPIXEL-1","width":1920}]"#).unwrap());
    }
    #[test]
    fn malformed_response_is_not_an_empty_desktop() {
        assert!(contains_output("[{}]").is_err());
    }
}
