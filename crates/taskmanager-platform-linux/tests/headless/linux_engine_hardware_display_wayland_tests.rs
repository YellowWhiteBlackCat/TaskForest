//! `refresh_hz` boundary tests for the Wayland compositor probe.
//!
//! Mounted under `engine::hardware::display::wayland` so the private helper
//! is reachable while the test body lives under `tests/` per the layout rule.

use super::refresh_hz;

/// `refresh_hz` converts a millihertz value to hertz, but only inside the
/// open interval `(0, 1_000_000)`. Each boundary of the `> 0 && < 1_000_000`
/// guard is driven on both sides so a `>`/`>=` or `<`/`<=` mutation, or an
/// `&&`/`||` swap, is observable.
#[test]
fn refresh_hz_accepts_only_the_open_interval() {
    // The two boundaries are exclusive: 0 and 1_000_000 are rejected.
    assert_eq!(refresh_hz(0), None, "zero millihertz is not a refresh rate");
    assert_eq!(
        refresh_hz(1_000_000),
        None,
        "one million millihertz (1000 Hz) is above the accepted span"
    );

    // Just inside each boundary is accepted.
    assert_eq!(refresh_hz(1), Some(0.001));
    assert_eq!(refresh_hz(999_999), Some(999.999));

    // A typical refresh rate converts correctly.
    assert_eq!(refresh_hz(60_000), Some(60.0));
    assert_eq!(refresh_hz(144_000), Some(144.0));

    // Negative values fail the `u32::try_from` conversion before the guard.
    assert_eq!(refresh_hz(-1), None);
    assert_eq!(refresh_hz(i32::MIN), None);
}
