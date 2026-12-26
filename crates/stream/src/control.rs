use sidepixel_display::Input;
use std::io;

#[derive(Default)]
pub(super) struct Decoder(Vec<u8>);

impl Decoder {
    pub fn feed(
        &mut self,
        bytes: &[u8],
        handle: &mut impl FnMut(Input) -> io::Result<()>,
    ) -> io::Result<()> {
        self.0.extend_from_slice(bytes);
        let mut pos = 0;
        while self.0.len() - pos >= 2 {
            let size = u16::from_be_bytes([self.0[pos], self.0[pos + 1]]) as usize;
            if size == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Phone ended session",
                ));
            }
            if size > 4097 {
                return Err(invalid());
            }
            if self.0.len() - pos < size + 2 {
                break;
            }
            let data = &self.0[pos + 2..pos + 2 + size];
            handle(parse(data)?)?;
            pos += size + 2;
        }
        self.0.drain(..pos);
        Ok(())
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid input message")
}
fn parse(data: &[u8]) -> io::Result<Input> {
    Ok(match *data {
        [1, a, b, c, d] => Input::Point(u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])),
        [2, a, b, c, d] => Input::Move(i16::from_be_bytes([a, b]), i16::from_be_bytes([c, d])),
        [3] => Input::Button(true),
        [4] => Input::Button(false),
        [5] => Input::Right,
        [6, a, b] => Input::Scroll(i16::from_be_bytes([a, b])),
        [7, ref bytes @ ..] => {
            let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
            if text.is_empty() || text.contains('\0') {
                return Err(invalid());
            }
            Input::Text(text.to_owned())
        }
        [8, key] => Input::Key(
            [
                "Return",
                "BackSpace",
                "Tab",
                "Escape",
                "Left",
                "Right",
                "Up",
                "Down",
            ]
            .get(key as usize)
            .ok_or_else(invalid)?,
        ),
        _ => return Err(invalid()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_and_coalesced() {
        let mut d = Decoder::default();
        let mut events = Vec::new();
        let mut push = |event| {
            events.push(event);
            Ok(())
        };
        d.feed(&[0, 5, 1, 128], &mut push).unwrap();
        d.feed(&[0, 255, 255, 0, 1, 3, 0, 1, 4], &mut push).unwrap();
        assert_eq!(
            events,
            [
                Input::Point(32768, 65535),
                Input::Button(true),
                Input::Button(false)
            ]
        );
    }
    #[test]
    fn fragmented_end_stops_before_subsequent_input() {
        let mut decoder = Decoder::default();
        let mut unexpected = |_| panic!("no input after session end");
        decoder.feed(&[0], &mut unexpected).unwrap();
        let error = decoder.feed(&[0, 0, 1, 3], &mut unexpected).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ConnectionAborted);
    }

    #[test]
    fn rejects_unknown_keys_and_oversized_frames() {
        assert!(parse(&[8, 90]).is_err());
        assert!(
            Decoder::default()
                .feed(&[255, 255], &mut |_| Ok(()))
                .is_err()
        );
    }
}
