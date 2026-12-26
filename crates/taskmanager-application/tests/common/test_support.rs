//! Shared test-only scratch support: a unique per-process root under the
//! repository `.tmp/` (never the system temp dir). Unit tests wired through
//! `src/*.rs` `#[path]` modules resolve this as `crate::test_support`.
//!
//! A POSIX permission test needs a filesystem that enforces mode bits. The
//! repository checkout may live on a FUSE mount that reports 0777 after
//! chmod(0600), turning a real permission assertion into a host artifact.
//! `TM_TEST_SCRATCH_ROOT` lets the gate point test scratch at its own
//! POSIX-capable scratch root while keeping the default in-repository path.

pub(crate) fn repo_temp_dir() -> std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let root = match std::env::var_os("TM_TEST_SCRATCH_ROOT") {
            Some(path) if !path.is_empty() => std::path::PathBuf::from(path),
            _ => {
                let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
                let workspace = if manifest.parent().and_then(std::path::Path::file_name)
                    == Some(std::ffi::OsStr::new("crates"))
                {
                    manifest
                        .parent()
                        .and_then(std::path::Path::parent)
                        .unwrap_or(manifest)
                } else {
                    manifest
                };
                workspace.join(".tmp").join("test-scratch")
            }
        };
        std::fs::create_dir_all(&root).expect("create repository test scratch");
        let unique = root.join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&unique).expect("create unique test scratch");
        unique
    })
    .to_path_buf()
}
