use sidepixel_display::{VideoSource, set_active};
use sidepixel_hyprland::Hyprland;
use std::{env, io, process::ExitCode};

const HELP: &str = "Usage: sidepixel <start|status|stop|stream LAN_IP [--text]>\nManage a virtual display. Stream a running display to Android.";

fn execute(display: &impl VideoSource) -> io::Result<()> {
    let mut args = env::args().skip(1);
    let active = match (args.next().as_deref(), args.next()) {
        (None | Some("--help" | "-h"), None) => {
            println!("{HELP}");
            return Ok(());
        }
        (Some("stream"), Some(address)) => {
            let show_text = match (args.next().as_deref(), args.next()) {
                (None, None) => false,
                (Some("--text"), None) => true,
                _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, HELP)),
            };
            let ip = address
                .parse()
                .map_err(|_| io::Error::other("Expected a local IPv4 address"))?;
            if !display.is_active()? {
                return Err(io::Error::other("Run sidepixel start first"));
            }
            return sidepixel_stream::serve(ip, show_text, |out| {
                display.capture(|source| sidepixel_stream::send_avc(source, out))
            });
        }
        (Some("status"), None) => display.is_active()?,
        (Some(command @ ("start" | "stop")), None) => {
            let desired = command == "start";
            set_active(display, desired)?;
            desired
        }
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, HELP)),
    };
    println!(
        "Virtual display: {}",
        if active { "active" } else { "inactive" }
    );
    Ok(())
}

fn main() -> ExitCode {
    match execute(&Hyprland) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sidepixel: {e}");
            ExitCode::FAILURE
        }
    }
}
