//! All Hyprland process calls and wire formats stay here.
mod input;
pub use input::Controls;
use nix::poll::{PollFd, PollFlags, poll};
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use sidepixel_display::{AvcSource, Display};
use std::{io, os::fd::AsFd, os::unix::process::CommandExt, process::Command};

// Let the transport check cancellation even if the compositor stalls.
struct CapturePipe(std::process::ChildStdout);
impl io::Read for CapturePipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut fds = [PollFd::new(self.0.as_fd(), PollFlags::POLLIN)];
        if poll(&mut fds, 100u16)? == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.0.read(buf)
    }
}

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
        consume: impl FnOnce(AvcSource<'_>) -> io::Result<()>,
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
                if fps == 30 { "avi" } else { "h264" },
                "-f",
                "pipe:1",
            ])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("Cannot start wf-recorder: {e}")))?;
        let mut pipe = CapturePipe(child.stdout.take().unwrap());
        let result = consume(if fps == 30 {
            AvcSource::Avi(&mut pipe)
        } else {
            AvcSource::AnnexB(&mut pipe)
        });
        // Give wf-recorder a chance to release its Wayland and VA-API buffers.
        let _ = kill(Pid::from_raw(child.id() as i32), Signal::SIGINT);
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
        let mut discard = [0; 16384];
        while child.try_wait()?.is_none() {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                break;
            }
            match io::Read::read(&mut pipe, &mut discard) {
                Ok(0) | Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
                _ => {}
            }
        }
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
