//! Explicit write-only terminal clipboard port. The NSH default clipboard
//! is in-process and is not proof that the user's clipboard changed.

use std::io::{self, Write};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use crossterm::clipboard::CopyToClipboard;
use crossterm::execute;
use nsh_core::JsonValue;
use nsh_core::access::Capabilities;
use nsh_core::element::host_call_with;
use nsh_core::host_channel::HostCallOptions;
use nsh_platform_tui::HostChannel;

const WRITE_CLIPBOARD: &str = "taskforest.clipboard.write";
// Stay below the usual single command limit after base64 expansion.
// Reject an oversized payload in full rather than copying a prefix.
const MAX_BYTES: usize = 64 * 1024;
const REPLY_WAIT: Duration = Duration::from_secs(1);

pub(super) fn capabilities() -> Capabilities {
    let mut grants = Capabilities::all();
    // The Rust root already uses the default application capabilities.
    // Add exactly the port this host supplies, not arbitrary NSH calls.
    grants.host.push(WRITE_CLIPBOARD.to_owned());
    grants
}

pub(super) async fn request(text: String) -> bool {
    if !valid_payload(&text) {
        return false;
    }
    matches!(
        host_call_with(
            WRITE_CLIPBOARD,
            JsonValue::String(text),
            HostCallOptions::default().timeout(REPLY_WAIT),
        )
        .await,
        Ok(JsonValue::Bool(true))
    )
}

fn valid_payload(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_BYTES
}

type WriteTask = Box<dyn FnOnce(&mut dyn Write) + Send>;

/// The engine grants a bounded request; the terminal thread serializes the
/// write between paints. Nothing reads back the user's clipboard or retries.
pub(super) struct ClipboardQueue(Receiver<WriteTask>);

impl ClipboardQueue {
    pub(super) fn bind(host: &HostChannel, enabled: bool) -> Self {
        let (send, receive) = sync_channel::<WriteTask>(1);
        host.handle(WRITE_CLIPBOARD, move |call| {
            if !enabled || call.is_post() || !call.data().as_str().is_some_and(valid_payload) {
                call.resolve(JsonValue::Bool(false));
                return;
            }
            // If a receipt waits too long or the terminal exits, drop the
            // queued data instead of writing after the action has expired.
            let accepted = std::time::Instant::now();
            let write: WriteTask = Box::new(move |sink| {
                let requested = accepted.elapsed() < REPLY_WAIT
                    && call
                        .data()
                        .as_str()
                        .is_some_and(|payload| write_osc52(sink, payload).is_ok());
                call.resolve(JsonValue::Bool(requested));
            });
            // On congestion the unanswered call is dropped; no second
            // attempt is made and none of the payload is written.
            let _ = send.try_send(write);
        });
        Self(receive)
    }

    pub(super) fn write_next(&self, mut output: impl Write) {
        if let Ok(write) = self.0.try_recv() {
            write(&mut output);
        }
    }
}

fn write_osc52(mut sink: &mut dyn Write, payload: &str) -> io::Result<()> {
    // Crossterm owns encoding, selector and terminator; arbitrary process
    // text cannot add a second control sequence to the terminal stream.
    execute!(
        &mut sink,
        CopyToClipboard::to_clipboard_from(payload.as_bytes())
    )
}

#[cfg(test)]
#[path = "../tests/headless/clipboard_transport_tests.rs"]
mod tests;
