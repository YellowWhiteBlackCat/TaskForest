//! Linux Unix-domain socket peer parsing from `ss -x` socket diagnostics.
//!
//! `ss` reports both the local and peer kernel socket inode for connected
//! Unix-domain sockets, plus the owning process when the current user can read
//! `/proc/<pid>/fd`. The parser preserves named paths (including spaces) and
//! leaves unobserved owners absent instead of guessing.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

use taskforest_core::core::process_telemetry::UdsSocketObservation;
use taskmanager_platform_portable::run_with_timeout;

/// Read live Unix-domain socket endpoint/peer associations with a bounded
/// timeout. A missing or failing `ss` command yields an empty observation list
/// rather than an invented topology.
pub(crate) fn read_unix_socket_observations() -> Vec<UdsSocketObservation> {
    let mut command = Command::new("ss");
    command.args(["-x", "-a", "-n", "-p", "-H"]);
    let Ok(output) = run_with_timeout(&mut command, Duration::from_millis(750)) else {
        return Vec::new();
    };
    if output.status.success() {
        parse_ss_unix_sockets(&String::from_utf8_lossy(&output.stdout))
    } else {
        Vec::new()
    }
}

/// Parse `ss -x -a -n -p -H` text into deterministic endpoint observations.
/// Lines without the fixed netid/state/queue and local/peer inode columns are
/// skipped rather than partially interpreted.
#[must_use]
pub fn parse_ss_unix_sockets(text: &str) -> Vec<UdsSocketObservation> {
    let mut by_inode = BTreeMap::new();
    for line in text.lines() {
        if let Some(observation) = parse_line(line) {
            by_inode.insert(observation.inode, observation);
        }
    }
    by_inode.into_values().collect()
}

fn parse_line(line: &str) -> Option<UdsSocketObservation> {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with("u_") {
        return None;
    }
    let (before_process, process_column) = match trimmed.find("users:((") {
        Some(index) => (&trimmed[..index], Some(&trimmed[index..])),
        None => (trimmed, None),
    };
    let tokens: Vec<&str> = before_process.split_whitespace().collect();
    if tokens.len() < 8 {
        return None;
    }
    let peer_port = tokens.last()?.parse::<u64>().ok()?;
    let peer_addr = tokens.get(tokens.len().checked_sub(2)?)?;
    let local_port_index = tokens.len().checked_sub(3)?;
    let inode = tokens.get(local_port_index)?.parse::<u64>().ok()?;
    if inode == 0 {
        return None;
    }
    let local_addr = tokens.get(4..local_port_index)?;
    if local_addr.is_empty() {
        return None;
    }
    let local_addr = local_addr.join(" ");
    let endpoint = (local_addr != "*").then_some(local_addr);
    let peer_endpoint = (*peer_addr != "*" && *peer_addr != "0").then(|| (*peer_addr).to_owned());
    let (owner_pid, owner_comm) = process_column.map_or((None, None), parse_owner);
    Some(UdsSocketObservation {
        inode,
        endpoint,
        peer_inode: (peer_port != 0).then_some(peer_port),
        peer_endpoint,
        owner_pid,
        owner_comm,
    })
}

fn parse_owner(column: &str) -> (Option<u32>, Option<String>) {
    let Some(rest) = column.strip_prefix("users:((") else {
        return (None, None);
    };
    let (comm, after) = parse_quoted_comm(rest.trim_start());
    let pid = parse_pid(after).or_else(|| parse_pid(rest));
    (pid, comm.filter(|value| !value.is_empty()))
}

fn parse_quoted_comm(input: &str) -> (Option<String>, &str) {
    let Some(rest) = input.strip_prefix('"') else {
        return (None, input);
    };
    let mut comm = String::new();
    let mut escaped = false;
    for (index, ch) in rest.char_indices() {
        if escaped {
            comm.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                let after = rest.get(index + ch.len_utf8()..).unwrap_or("");
                return (Some(comm), after);
            }
            _ => comm.push(ch),
        }
    }
    (Some(comm), "")
}

fn parse_pid(input: &str) -> Option<u32> {
    let start = input.find("pid=")?.checked_add("pid=".len())?;
    let digits: String = input
        .get(start..)?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
#[path = "../../../../tests/headless/linux_engine_process_telemetry_uds_peers_tests.rs"]
mod tests;
