//! FFmpeg's non-seekable, video-only AVI output. Only the H.264 payload
//! crosses the network. Keep polling input and cancellation on stalled reads.
use std::io::{self, Read, Write};

fn fill(reader: &mut dyn Read, out: &mut dyn Write, mut bytes: &mut [u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        match reader.read(bytes) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Capture ended",
                ));
            }
            Ok(n) => bytes = &mut bytes[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => out.flush()?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub(super) fn send(reader: &mut dyn Read, out: &mut dyn Write) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid recorder AVI stream");
    let mut header = [0; 12];
    fill(reader, out, &mut header)?;
    if &header[..4] != b"RIFF" || &header[8..] != b"AVI " {
        return Err(invalid());
    }
    let mut video = false;
    let mut packet = Vec::new();
    loop {
        fill(reader, out, &mut header[..8])?;
        let mut size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        if !video && &header[..4] == b"LIST" {
            fill(reader, out, &mut header[8..])?;
            if &header[8..] == b"movi" {
                video = true;
                continue;
            }
            size = size.checked_sub(4).ok_or_else(invalid)?;
        }
        if size > 4 * 1024 * 1024 || (video && &header[..4] != b"00dc") {
            return Err(invalid());
        }
        // RIFF chunks are padded to even lengths. Empty chunks are skipped frames.
        packet.resize(4 + size.next_multiple_of(2), 0);
        fill(reader, out, &mut packet[4..])?;
        if video && size != 0 {
            packet[..4].copy_from_slice(&(size as u32).to_be_bytes());
            out.write_all(&packet[..4 + size])?;
            out.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_last_complete_frame_without_lookahead() {
        let mut stream = &b"RIFF____AVI LIST\x04\0\0\0hdrlLIST____movi00dc\x03\0\0\0abc\x0000dc\0\0\0\x0000dc\x02\0\0\0de"[..];
        let mut out = vec![];
        assert_eq!(
            send(&mut stream, &mut out).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(out, b"\0\0\0\x03abc\0\0\0\x02de");
    }

    #[test]
    fn rejects_oversized_payload_before_allocation() {
        let mut stream = &b"RIFF____AVI LIST____movi00dc\xff\xff\xff\xff"[..];
        assert_eq!(
            send(&mut stream, &mut vec![]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
