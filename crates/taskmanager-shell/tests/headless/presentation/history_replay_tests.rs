use super::*;

#[test]
fn replay_clock_text_keeps_seconds_and_widens_at_one_hour() {
    assert_eq!(replay_clock_text(0), "00:00");
    assert_eq!(replay_clock_text(59_999), "00:59");
    assert_eq!(replay_clock_text(61_000), "01:01");
    assert_eq!(replay_clock_text(3_599_000), "59:59");
    assert_eq!(replay_clock_text(3_600_000), "1:00:00");
    assert_eq!(replay_clock_text(7_325_000), "2:02:05");
}
