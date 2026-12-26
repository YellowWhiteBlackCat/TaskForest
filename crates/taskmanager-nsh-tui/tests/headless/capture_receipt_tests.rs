//! The painted-frame receipt the private capture runner waits for.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use taskmanager_application::i18n::Language;

use crate::profile::TerminalProfile;

fn scratch() -> &'static PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let workspace = manifest
            .parent()
            .and_then(std::path::Path::parent)
            .expect("crate lives under the workspace");
        let root = workspace.join(".tmp").join("test-scratch");
        fs::create_dir_all(&root).expect("create repository scratch");
        let unique = root.join(format!(
            "receipt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ));
        fs::create_dir_all(&unique).expect("create unique scratch");
        unique
    })
}

#[test]
fn the_receipt_writes_the_expected_markers_once() {
    let path = scratch().join("markers.log");
    let profile = TerminalProfile::from_signals(
        Some("xterm-256color"),
        None,
        false,
        None,
        Some("en_US.UTF-8"),
        Language::En,
    );
    let mut receipt = super::CaptureReceipt {
        path: Some(OsString::from(path.to_string_lossy().into_owned())),
        profile,
        page: "performance",
        marked: false,
    };
    receipt.mark_painted().expect("write marker");
    receipt.mark_painted().expect("repeat is a no-op");
    let text = fs::read_to_string(&path).expect("read marker");
    assert_eq!(
        text,
        "TUI_CAPTURE_MARKER event=demo_data_ready mode=demo\n\
         TUI_CAPTURE_MARKER event=frame_ready page=performance\n\
         TUI_CAPTURE_MARKER event=terminal_profile language=en glyphs=unicode color=ansi256\n"
    );
}
