//! Transactional single-file publication shared by diagnostic export workers.
//!
//! Staging and backup files live beside the destination so a rename is atomic
//! on the same filesystem. Every failure path removes the staging file and
//! restores the previous destination where possible.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TRANSACTION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublishFailureKind {
    Inspect,
    Stage,
    Commit,
    Rollback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PublishFailure {
    pub kind: PublishFailureKind,
    pub detail: String,
}

impl PublishFailure {
    fn new(kind: PublishFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

pub(crate) fn publish_text_file(
    destination: &Path,
    contents: &str,
    tag: &str,
) -> Result<PathBuf, PublishFailure> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) if metadata.file_type().is_file() => {}
        Ok(_) => {
            return Err(PublishFailure::new(
                PublishFailureKind::Inspect,
                format!(
                    "refuse to replace non-regular export path {}",
                    destination.display()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(PublishFailure::new(
                PublishFailureKind::Inspect,
                format!("inspect export path {}: {error}", destination.display()),
            ));
        }
    }
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export.json".to_owned());
    let (staged, backup) = stage_file(parent, &file_name, contents, tag)?;
    let mut backup_moved = false;
    match fs::rename(destination, &backup) {
        Ok(()) => backup_moved = true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            let _ = fs::remove_file(&staged);
            return Err(PublishFailure::new(
                PublishFailureKind::Commit,
                format!("back up {}: {error}", destination.display()),
            ));
        }
    }
    if let Err(error) = fs::rename(&staged, destination) {
        let _ = fs::remove_file(&staged);
        let mut detail = format!("commit {}: {error}", destination.display());
        if backup_moved && fs::rename(&backup, destination).is_err() {
            detail.push_str("; backup retained");
        }
        return Err(PublishFailure::new(PublishFailureKind::Rollback, detail));
    }
    if backup_moved
        && let Err(error) = fs::remove_file(&backup)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(PublishFailure::new(
            PublishFailureKind::Rollback,
            format!("remove backup {}: {error}", backup.display()),
        ));
    }
    Ok(destination.to_path_buf())
}

fn stage_file(
    parent: &Path,
    file_name: &str,
    contents: &str,
    tag: &str,
) -> Result<(PathBuf, PathBuf), PublishFailure> {
    loop {
        let sequence = NEXT_TRANSACTION.fetch_add(1, Ordering::Relaxed);
        let staged = parent.join(format!(
            ".{file_name}.{tag}-{}-{sequence}.tmp",
            std::process::id()
        ));
        let backup = parent.join(format!(
            ".{file_name}.{tag}-{}-{sequence}.bak",
            std::process::id()
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
        {
            Ok(mut file) => {
                if let Err(error) = file.write_all(contents.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(&staged);
                    return Err(PublishFailure::new(
                        PublishFailureKind::Stage,
                        format!("write {}: {error}", staged.display()),
                    ));
                }
                return Ok((staged, backup));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(PublishFailure::new(
                    PublishFailureKind::Stage,
                    format!("stage {}: {error}", staged.display()),
                ));
            }
        }
    }
}
