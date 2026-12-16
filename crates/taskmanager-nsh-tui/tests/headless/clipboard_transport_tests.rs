//! test-intent: behavior
//! A hostile-looking string is only base64 data in the single write command.

use super::{MAX_BYTES, valid_payload, write_osc52};

#[test]
fn clipboard_encoding_cannot_replay_embedded_terminal_commands() {
    let mut output = Vec::new();
    write_osc52(&mut output, "\u{1b}]52;c;extra\u{7}\n").expect("isolated byte sink");
    assert_eq!(output, b"\x1b]52;c;G101MjtjO2V4dHJhBwo=\x1b\\");
    assert!(!output.windows(5).any(|bytes| bytes == b"extra"));
}

#[test]
fn clipboard_rejects_a_large_utf8_payload_without_truncating() {
    assert!(valid_payload(&"z".repeat(MAX_BYTES)));
    assert!(!valid_payload(&("z".repeat(MAX_BYTES) + "汉")));
    assert!(!valid_payload(""));
}
