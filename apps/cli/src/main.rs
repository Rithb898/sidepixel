use sidepixel_display::{Display, set_active};
use sidepixel_hyprland::Hyprland;
use std::{env, io, process::ExitCode};

const HELP: &str = "Usage: sidepixel <start|status|stop>\nManage a virtual display. Phone streaming is not yet available.";

fn execute(display: &dyn Display) -> io::Result<()> {
    let mut args = env::args().skip(1);
    let active = match (args.next().as_deref(), args.next()) {
        (None | Some("--help" | "-h"), None) => {
            println!("{HELP}");
            return Ok(());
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
