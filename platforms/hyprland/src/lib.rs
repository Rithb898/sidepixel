//! All Hyprland process calls and wire formats stay here.
mod input;
pub use input::Controls;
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

impl sidepixel_display::VideoSource for Hyprland {
    /// Capture only our named output. Reap the recorder even on network errors.
    fn capture(
        &self,
        fps: u8,
        consume: impl FnOnce(&mut dyn io::Read) -> io::Result<()>,
    ) -> io::Result<()> {
        use std::process::Stdio;
        if !self.is_active()? {
            return Err(io::Error::other("Start the virtual display first"));
        }
        let mut child = Command::new("wf-recorder")
            .args([
                "-o",
                OUTPUT,
                "-D",
                // At native refresh, use capture timestamps. Forcing a constant
                // rate duplicates stale frames when the compositor is busy.
                if fps == 60 { "-B" } else { "-r" },
                &fps.to_string(),
                "-c",
                "h264_vaapi",
                "-d",
                "/dev/dri/renderD128",
                "-p",
                "bf=0",
                "-p",
                &format!("g={fps}"),
                "-p",
                "aud=1",
                "-p",
                "async_depth=1",
                "-m",
                "h264",
                "-f",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("Cannot start wf-recorder: {e}")))?;
        let result = consume(&mut child.stdout.take().unwrap());
        let _ = child.kill();
        child.wait()?;
        result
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
