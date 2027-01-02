//! The optional PIN that guards Host controls on the LAN (`KARAOKE_HOST_PIN`).
//!
//! With no PIN, any admitted participant may open Host controls, as ADR 0015 decided. With a
//! PIN, the LAN Host page grants the host role only to a participant who entered it during
//! this server session. The loopback Host controls on the server machine never ask for it.

use std::fmt;

/// The fewest digits a PIN may have.
pub(crate) const MIN_DIGITS: usize = 4;
/// The most digits a PIN may have.
pub(crate) const MAX_DIGITS: usize = 12;

/// A host PIN of 4 to 12 ASCII digits. Debug output always redacts it.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct HostPin(String);

impl HostPin {
    /// Accepts 4 to 12 ASCII digits and nothing else.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let digits = (MIN_DIGITS..=MAX_DIGITS).contains(&text.len())
            && text.bytes().all(|byte| byte.is_ascii_digit());
        digits.then(|| Self(text.to_owned()))
    }

    /// Whether `attempt` is this PIN. Equal-length attempts are compared without an early
    /// exit, so the answer time does not tell how many leading digits were right.
    pub(crate) fn matches(&self, attempt: &str) -> bool {
        let expected = self.0.as_bytes();
        let attempt = attempt.as_bytes();
        expected.len() == attempt.len()
            && expected
                .iter()
                .zip(attempt)
                .fold(0_u8, |difference, (left, right)| {
                    difference | (left ^ right)
                })
                == 0
    }
}

impl fmt::Debug for HostPin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("HostPin([redacted])")
    }
}

#[cfg(test)]
mod tests {
    use super::HostPin;

    #[test]
    fn a_pin_is_four_to_twelve_digits() {
        for accepted in ["0000", "1234", "000000000000"] {
            assert!(HostPin::parse(accepted).is_some(), "{accepted} is a PIN");
        }
        for refused in [
            "",
            "123",
            "1234567890123",
            "12a4",
            " 1234",
            "１２３４",
            "-123",
        ] {
            assert!(
                HostPin::parse(refused).is_none(),
                "{refused:?} is not a PIN"
            );
        }
    }

    #[test]
    fn only_the_exact_digits_match() {
        let pin = HostPin::parse("2580").expect("a PIN");
        assert!(pin.matches("2580"));
        for wrong in ["2581", "258", "25800", "", "0852", "2580 "] {
            assert!(!pin.matches(wrong), "{wrong:?} is not the PIN");
        }
    }

    #[test]
    fn debug_output_never_shows_the_digits() {
        let pin = HostPin::parse("97531").expect("a PIN");
        assert_eq!(format!("{pin:?}"), "HostPin([redacted])");
        assert!(!format!("{:?}", Some(pin)).contains("97531"));
    }
}
