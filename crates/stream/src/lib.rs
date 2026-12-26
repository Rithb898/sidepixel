//! One authenticated receiver per ephemeral TLS identity.
mod avi;
mod control;

pub fn send_avc(source: sidepixel_display::AvcSource<'_>, out: &mut dyn Write) -> io::Result<()> {
    use sidepixel_display::AvcSource;
    match source {
        AvcSource::AnnexB(reader) => send_annex_b(reader, out),
        AvcSource::Avi(reader) => avi::send(reader, out),
    }
}
use qrcode::{QrCode, render::unicode::Dense1x2};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::PrivatePkcs8KeyDer};
use sidepixel_display::Input;
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn serve(
    ip: Ipv4Addr,
    show_text: bool,
    interactive: bool,
    cancelled: impl Fn() -> bool,
    mut input: impl FnMut(Input) -> io::Result<()>,
    mut capture: impl FnMut(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
        return Err(io::Error::other("Specify a local interface address"));
    }
    let listener = TcpListener::bind((ip, 0))?;
    let identity = rcgen::generate_simple_self_signed(vec!["sidepixel.local".into()])
        .map_err(io::Error::other)?;
    let pin = hex(digest::digest(&digest::SHA256, identity.cert.der()).as_ref());
    let key = PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der());
    let config = Arc::new(
        ServerConfig::builder_with_provider(rustls::crypto::aws_lc_rs::default_provider().into())
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(vec![identity.cert.der().clone()], key.into())
            .map_err(io::Error::other)?,
    );
    let mut secret = [0u8; 16];
    SystemRandom::new()
        .fill(&mut secret)
        .map_err(|_| io::Error::other("No secure randomness"))?;
    let token = hex(&secret);
    let version = if interactive { "SP4" } else { "SP3" };
    let payload = format!(
        "{version} {ip} {} {pin} {token}",
        listener.local_addr()?.port()
    );
    if show_text {
        println!("{payload}");
    }
    let qr = QrCode::new(payload).map_err(|_| io::Error::other("QR encoding failed"))?;
    println!(
        "Scan in Sidepixel. Keep this single-use code private.\n{}",
        qr.render::<Dense1x2>()
            .dark_color(Dense1x2::Light)
            .light_color(Dense1x2::Dark)
            .build()
    );
    // The QR credential is retired after pairing. Only the paired phone
    // knows the random resume credential sent over the pinned TLS channel.
    let mut credential: [u8; 32] = token.as_bytes().try_into().unwrap();
    let mut deadline = None;
    listener.set_nonblocking(true)?;
    loop {
        if cancelled() || deadline.is_some_and(|end| Instant::now() >= end) {
            return Ok(());
        }
        let (socket, _) = match listener.accept() {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            other => other?,
        };
        socket.set_nonblocking(false)?;
        match authenticate(socket, config.clone(), &credential) {
            Ok(mut channel) => {
                if let Some(end) = deadline {
                    if Instant::now() >= end {
                        return Ok(());
                    }
                    println!("Phone reconnected.");
                } else {
                    channel.read_exact(&mut credential)?;
                    println!("Phone paired. Starting capture.");
                }
                let mut held = false;
                let mut duplex = Duplex {
                    channel,
                    decoder: control::Decoder::default(),
                    input: &mut |event| {
                        if let Input::Button(down) = event {
                            held = down;
                        }
                        input(event)
                    },
                    cancelled: &cancelled,
                };
                let result = capture(&mut duplex);
                drop(duplex);
                if held {
                    input(Input::Button(false))?;
                }
                match result {
                    Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => return Ok(()),
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::BrokenPipe
                                | io::ErrorKind::ConnectionReset
                                | io::ErrorKind::TimedOut
                                | io::ErrorKind::WouldBlock
                        ) && !cancelled() =>
                    {
                        deadline = Some(Instant::now() + Duration::from_secs(20));
                        println!("Connection lost. Waiting up to 20 seconds for the paired phone.");
                    }
                    _ if cancelled() => return Ok(()),
                    other => return other,
                }
            }
            Err(e) => eprintln!("Pairing failed: {e}"),
        }
    }
}

fn authenticate(
    socket: TcpStream,
    config: Arc<ServerConfig>,
    token: &[u8],
) -> io::Result<StreamOwned<ServerConnection, TcpStream>> {
    socket.set_nodelay(true)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    let conn = ServerConnection::new(config).map_err(io::Error::other)?;
    let mut channel = StreamOwned::new(conn, socket);
    let mut received = [0; 32];
    channel.read_exact(&mut received)?;
    if received != token {
        return Err(io::Error::other("Invalid session code"));
    }
    Ok(channel)
}

/// The encoder emits an access unit delimiter (NAL type 9) before each frame.
/// Keep partial delimiters across pipe reads and bound memory on invalid input.
fn send_annex_b(mut source: impl Read, out: &mut dyn Write) -> io::Result<()> {
    let mut buf = [0; 16384];
    let mut frame = Vec::new();
    loop {
        let n = match source.read(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                out.flush()?;
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Capture ended",
            ));
        }
        for &byte in &buf[..n] {
            frame.push(byte);
            if frame.len() > 4 * 1024 * 1024 {
                return Err(io::Error::other("Missing AVC delimiter or oversized frame"));
            }
            if byte == 9 && frame.len() > 5 && frame.ends_with(&[0, 0, 1, 9]) {
                let len = frame.len()
                    - if frame.ends_with(&[0, 0, 0, 1, 9]) {
                        5
                    } else {
                        4
                    };
                out.write_all(&(len as u32).to_be_bytes())?;
                out.write_all(&frame[..len])?;
                out.flush()?;
                frame.drain(..len);
            }
        }
    }
}

// Drain a bounded amount of authenticated input at each video frame boundary.
// The TLS connection has one owner, so writes and reads share session state.
struct Duplex<'a> {
    channel: StreamOwned<ServerConnection, TcpStream>,
    decoder: control::Decoder,
    input: &'a mut dyn FnMut(Input) -> io::Result<()>,
    cancelled: &'a dyn Fn() -> bool,
}
// Android may close the socket without a TLS close_notify on Back. Treat
// this as a disconnect only during streaming, never during authentication
// or when the capture process itself returns EOF.
fn network_error(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        io::ErrorKind::ConnectionReset.into()
    } else {
        error
    }
}

impl Write for Duplex<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.channel.write(bytes).map_err(network_error)
    }
    fn flush(&mut self) -> io::Result<()> {
        if (self.cancelled)() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let stream = &mut self.channel;
        stream.flush().map_err(network_error)?;
        // One touch sequence can produce several TLS records per video frame.
        // Drain the current burst without waiting for more input.
        let mut buf = [0u8; 8192];
        let mut used = 0;
        stream.sock.set_nonblocking(true)?;
        while used < buf.len() {
            match stream.read(&mut buf[used..]).map_err(network_error) {
                Ok(0) if used > 0 => break,
                Ok(0) => return Err(io::ErrorKind::BrokenPipe.into()),
                Ok(n) => used += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        stream.sock.set_nonblocking(false)?;
        self.decoder.feed(&buf[..used], &mut self.input)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_frames_across_reads() {
        let mut input = vec![0, 0, 0, 1, 9, 16, 0, 0, 1, 5];
        input.resize(16382, 42);
        input.extend([0, 0, 0, 1, 9, 16, 0, 0, 1, 1, 0, 0, 1, 9]);
        let mut result = Vec::new();
        assert_eq!(
            send_annex_b(&input[..], &mut result).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(&result[..4], &16382u32.to_be_bytes());
        assert_eq!(&result[4..16386], &input[..16382]);
        assert_eq!(&result[16386..16390], &10u32.to_be_bytes());
        assert_eq!(&result[16390..], &input[16382..16392]);
    }
}
