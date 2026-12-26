use sidepixel_display::{Display, VideoSource, set_active};
use sidepixel_hyprland::{Controls, Hyprland};
use std::{
    env,
    fs::File,
    io,
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
};

const HELP: &str = "Usage: sidepixel start [LAN_IP] [--text] [--view-only] [--fps 30|60]\n       sidepixel status | stop | display | stream LAN_IP [--text]";
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
fn local_ip() -> io::Result<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    // Route lookup only. No packet is sent.
    socket.connect("192.0.2.1:9")?;
    match socket.local_addr()?.ip() {
        std::net::IpAddr::V4(ip) => Ok(ip),
        _ => Err(io::Error::other("Specify the computer's LAN IPv4 address")),
    }
}
fn runtime() -> io::Result<PathBuf> {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("Missing XDG_RUNTIME_DIR"))
}
fn execute(display: &Hyprland) -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("--help");
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, HELP);
    if !matches!(command, "start" | "stream") && args.len() > 1 {
        return Err(invalid());
    }
    match command {
        "--help" | "-h" => println!("{HELP}"),
        "status" => println!(
            "Virtual display: {}",
            if display.is_active()? {
                "active"
            } else {
                "inactive"
            }
        ),
        "display" => set_active(display, true)?,
        "stop" => {
            // Never detach an output while the session still has a recorder.
            let dir = runtime()?;
            let lock = File::create(dir.join("sidepixel.lock"))?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            loop {
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(std::fs::TryLockError::Error(e)) => return Err(e),
                    Err(std::fs::TryLockError::WouldBlock) => {}
                }
                if std::time::Instant::now() >= deadline {
                    return Err(io::Error::other(
                        "Session still shutting down, leaving display attached",
                    ));
                }
                match std::fs::remove_file(dir.join("sidepixel.running")) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            set_active(display, false)?;
        }
        "start" | "stream" => {
            let mut ip = None;
            let mut text = false;
            let mut view_only = command == "stream";
            let mut fps = 30;
            let mut options = args[1..].iter();
            while let Some(arg) = options.next() {
                match arg.as_str() {
                    "--fps" => {
                        fps = match options.next().map(String::as_str) {
                            Some("30") => 30,
                            Some("60") => 60,
                            _ => return Err(invalid()),
                        }
                    }
                    "--text" => text = true,
                    "--view-only" => view_only = true,
                    value if ip.is_none() => {
                        ip = Some(value.parse::<Ipv4Addr>().map_err(|_| invalid())?)
                    }
                    _ => return Err(invalid()),
                }
            }
            let ip = match ip {
                Some(ip) => ip,
                None => local_ip()?,
            };
            let dir = runtime()?;
            let lock = File::create(dir.join("sidepixel.lock"))?;
            lock.try_lock()
                .map_err(|_| io::Error::other("Sidepixel is already running"))?;
            let marker = dir.join("sidepixel.running");
            ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::Relaxed))
                .map_err(io::Error::other)?;
            let create = !display.is_active()?;
            if create && command == "stream" {
                return Err(io::Error::other("Run sidepixel display first"));
            }
            File::create(&marker)?;
            if create {
                set_active(display, true)?;
            }
            let result = (|| {
                let mode = if fps == 60 {
                    "native capture, 60 fps target"
                } else {
                    "low latency, 30 fps target"
                };
                println!("Sidepixel on {ip} ({mode}). Press Ctrl+C to end this session.");
                let controls = if view_only {
                    None
                } else {
                    println!(
                        "The paired phone can move your mouse and type in the focused window. Use --view-only to disable input."
                    );
                    Some(Controls::connect()?)
                };
                sidepixel_stream::serve(
                    ip,
                    text,
                    !view_only,
                    || INTERRUPTED.load(Ordering::Relaxed) || !marker.exists(),
                    |event| match &controls {
                        Some(c) => {
                            if let Err(error) = c.apply(event) {
                                eprintln!("Could not deliver input: {error}");
                            }
                            Ok(())
                        }
                        None => Ok(()),
                    },
                    |out| display.capture(fps, |source| sidepixel_stream::send_avc(source, out)),
                )
            })();
            let stopped = !marker.exists();
            let _ = std::fs::remove_file(marker);
            if create {
                set_active(display, false)?;
            }
            if !stopped && !INTERRUPTED.load(Ordering::Relaxed) {
                result?;
            }
        }
        _ => return Err(invalid()),
    }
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
