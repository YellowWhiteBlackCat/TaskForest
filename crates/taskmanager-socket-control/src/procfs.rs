//! Pure Linux procfs identity parsers shared by the socket-inventory scanner
//! and the controlled TCP disconnect revalidation boundary.
//!
//! One authority for the two procfs facts the teardown boundary depends on:
//! the provider-native process start token (`/proc/<pid>/stat` field 22) and
//! the socket inode carried by a `/proc/<pid>/fd/<n>` readlink target. The
//! scanner and the privileged helper must decode them identically or the
//! exact-identity comparison could never match.

/// Parse `/proc/<pid>/stat` into the provider-native start token.
///
/// The token is field 22 (`starttime`, clock ticks since boot) counted after
/// the final `)` of the `comm` field, so a process name containing spaces or
/// parentheses cannot shift the column. Malformed text yields `None` rather
/// than a fabricated zero.
#[must_use]
pub fn parse_proc_stat_start_token(text: &str) -> Option<u64> {
    let right_paren = text.rfind(')')?;
    text.get(right_paren + 1..)?
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

/// Parse one `/proc/<pid>/fd/<n>` readlink target into its socket inode.
#[must_use]
pub fn parse_socket_inode_target(target: &str) -> Option<u64> {
    target
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse::<u64>()
        .ok()
}

#[cfg(test)]
#[path = "../tests/headless/procfs_parsers.rs"]
mod tests;
