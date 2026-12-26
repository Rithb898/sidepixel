//! Lifecycle of one virtual desktop output reserved for Sidepixel.
use std::io;

pub trait Display {
    fn is_active(&self) -> io::Result<bool>;
    fn create(&self) -> io::Result<()>;
    fn remove(&self) -> io::Result<()>;
}

pub enum AvcSource<'a> {
    AnnexB(&'a mut dyn io::Read),
    Avi(&'a mut dyn io::Read),
}

/// A desktop that supplies H.264 with initial SPS/PPS.
pub trait VideoSource: Display {
    fn capture(
        &self,
        fps: u8,
        consume: impl FnOnce(AvcSource<'_>) -> io::Result<()>,
    ) -> io::Result<()>;
}

/// Repeated requests leave an already configured desktop untouched.
pub fn set_active(display: &dyn Display, desired: bool) -> io::Result<()> {
    if display.is_active()? == desired {
        return Ok(());
    }
    if desired {
        display.create()?
    } else {
        display.remove()?
    }
    if display.is_active()? != desired {
        return Err(io::Error::other(
            "Virtual display did not reach the requested state",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Fake {
        active: Cell<bool>,
        stuck: bool,
    }
    impl Display for Fake {
        fn is_active(&self) -> io::Result<bool> {
            Ok(self.active.get())
        }
        fn create(&self) -> io::Result<()> {
            assert!(!self.active.get());
            self.active.set(!self.stuck);
            Ok(())
        }
        fn remove(&self) -> io::Result<()> {
            assert!(self.active.replace(false));
            Ok(())
        }
    }
    #[test]
    fn repeated_requests_are_safe() {
        let display = Fake::default();
        for active in [false, true, true, false, false] {
            set_active(&display, active).unwrap();
            assert_eq!(display.active.get(), active);
        }
    }
    #[test]
    fn detects_ignored_creation() {
        let display = Fake {
            stuck: true,
            ..Fake::default()
        };
        assert!(set_active(&display, true).is_err());
    }
}

#[derive(Debug, PartialEq)]
pub enum Input {
    Point(u16, u16),
    Move(i16, i16),
    Button(bool),
    Right,
    Scroll(i16),
    Text(String),
    Key(&'static str),
}
