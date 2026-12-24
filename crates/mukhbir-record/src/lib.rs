//! Records which processes start and where they connect, using Windows' live events (ETW).
//!
//! Only an admin may listen to them, so `record` runs in the helper. `Pipes` runs in the app,
//! which has normal rights. Two one-way pipes join them. The app can say only two things, each
//! a single byte, so there is nothing for the helper to misunderstand.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{OrderSender, Pipes, Receiver, clean_up, is_on_a_local_drive, record};

/// Makes the names of the pipes impossible to guess.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Channel(String);

impl Channel {
    /// Only this exact form, so it can never lead to a pipe on another computer.
    pub fn parse(text: &str) -> Option<Self> {
        let is_plain = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        (text.len() == 32 && text.bytes().all(is_plain)).then(|| Self(text.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the app can ask of the helper.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Order {
    ListRunning,
    Stop,
}

impl Order {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn byte(self) -> u8 {
        match self {
            Self::ListRunning => b'l',
            Self::Stop => b's',
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn from_byte(byte: u8) -> Option<Self> {
        [Self::ListRunning, Self::Stop]
            .into_iter()
            .find(|order| order.byte() == byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_cannot_lead_anywhere_else() {
        assert!(Channel::parse(&"0a".repeat(16)).is_some());
        for bad in [
            "",
            "a",
            &"A".repeat(32),
            r"\\192.0.2.1\pipe\aaaaaaaaaaaaaaa",
            &"é".repeat(16),
        ] {
            assert_eq!(Channel::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_two_orders_exist() {
        let known = (0..=u8::MAX).filter_map(Order::from_byte).count();
        assert_eq!(known, 2);
    }
}
