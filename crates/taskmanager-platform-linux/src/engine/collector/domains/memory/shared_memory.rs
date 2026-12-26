//! Bounded cross-process scan of shared-memory and POSIX-semaphore mappings
//! in `/proc`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use taskforest_core::core::metrics::{
    PosixSemaphoreConsumers, SharedMemoryCrossAudit, SharedMemoryMappingKind,
    SharedMemoryMappingReference, classify_shared_memory_mapping, shared_memory_cross_audit,
};

/// Process directories visited per audit sample.
const MAX_SHARED_MEMORY_PROCESSES: usize = 1_024;
/// Map lines read from one process per audit sample.
const MAX_SHARED_MEMORY_MAP_LINES: usize = 4_096;
/// Per-process object references carried into the owner fold.
const MAX_SHARED_MEMORY_REFERENCES: usize = 4_096;
/// Distinct POSIX semaphore consumer names carried by one scan.
const MAX_POSIX_SEMAPHORE_CONSUMER_NAMES: usize = 256;

/// One combined procfs scan result: the cross-process shared-memory audit
/// plus observed POSIX named-semaphore consumer PIDs. Consumer observations
/// are `Some` only when the bounded PID and map-line scan completed without
/// permission errors or truncation; otherwise absence cannot be claimed.
#[derive(Debug, Clone, Default)]
pub(super) struct SharedMemoryProcScan {
    pub(super) cross_audit: SharedMemoryCrossAudit,
    pub(super) posix_semaphore_consumers: Option<Vec<PosixSemaphoreConsumers>>,
}

#[derive(Debug)]
struct ParsedMapEntry {
    shared_mapping: Option<ParsedSharedMapping>,
    semaphore_name: Option<String>,
}

#[derive(Debug)]
struct ParsedSharedMapping {
    kind: SharedMemoryMappingKind,
    name: String,
    inode: u64,
    bytes: u64,
}

/// Read shared-memory and POSIX-semaphore mapping lines from
/// `<proc_root>/<pid>/maps` across process boundaries.
pub(super) fn collect_shared_memory_scan(proc_root: &Path) -> SharedMemoryProcScan {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return SharedMemoryProcScan::default();
    };
    let mut complete = true;
    let mut pids: Vec<u32> = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            complete = false;
            continue;
        };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
            .filter(|pid| *pid > 0)
        else {
            continue;
        };
        pids.push(pid);
    }
    pids.sort_unstable();
    if pids.len() > MAX_SHARED_MEMORY_PROCESSES {
        pids.truncate(MAX_SHARED_MEMORY_PROCESSES);
        complete = false;
    }

    let mut references = Vec::new();
    let mut semaphore_consumers: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for pid in pids {
        collect_process_mappings(
            proc_root,
            pid,
            &mut references,
            &mut semaphore_consumers,
            &mut complete,
        );
        if references.len() >= MAX_SHARED_MEMORY_REFERENCES {
            references.truncate(MAX_SHARED_MEMORY_REFERENCES);
            complete = false;
            break;
        }
    }
    let posix_semaphore_consumers = complete.then(|| {
        semaphore_consumers
            .into_iter()
            .map(|(name, pids)| PosixSemaphoreConsumers {
                name,
                pids: pids.into_iter().collect(),
            })
            .collect()
    });
    SharedMemoryProcScan {
        cross_audit: shared_memory_cross_audit(&references),
        posix_semaphore_consumers,
    }
}

fn collect_process_mappings(
    proc_root: &Path,
    pid: u32,
    references: &mut Vec<SharedMemoryMappingReference>,
    semaphore_consumers: &mut BTreeMap<String, BTreeSet<u32>>,
    complete: &mut bool,
) {
    let path = proc_root.join(pid.to_string()).join("maps");
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(_) => {
            *complete = false;
            return;
        }
    };
    let mut objects: BTreeMap<(SharedMemoryMappingKind, String, u64), (u64, u64)> = BTreeMap::new();
    let mut mapped_semaphores: BTreeSet<String> = BTreeSet::new();
    for (lines_read, line) in BufReader::new(file).lines().enumerate() {
        if lines_read >= MAX_SHARED_MEMORY_MAP_LINES {
            *complete = false;
            break;
        }
        let Ok(line) = line else {
            *complete = false;
            break;
        };
        let Some(entry) = parse_map_line(&line) else {
            continue;
        };
        if let Some(mapping) = entry.shared_mapping {
            let entry = objects
                .entry((mapping.kind, mapping.name, mapping.inode))
                .or_insert((0, 0));
            entry.0 = entry.0.saturating_add(1);
            entry.1 = entry.1.saturating_add(mapping.bytes);
        }
        if let Some(name) = entry.semaphore_name {
            mapped_semaphores.insert(name);
        }
    }
    for ((kind, name, inode), (mapping_count, mapped_bytes)) in objects {
        references.push(SharedMemoryMappingReference {
            pid,
            kind,
            name,
            inode,
            mapping_count,
            mapped_bytes,
        });
    }
    for name in mapped_semaphores {
        if !semaphore_consumers.contains_key(&name)
            && semaphore_consumers.len() >= MAX_POSIX_SEMAPHORE_CONSUMER_NAMES
        {
            *complete = false;
            continue;
        }
        semaphore_consumers.entry(name).or_default().insert(pid);
    }
}

fn parse_map_line(line: &str) -> Option<ParsedMapEntry> {
    let mut rest = line;
    let mut fields = [""; 5];
    for field in &mut fields {
        rest = rest.trim_start();
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        *field = rest.get(..end)?;
        rest = rest.get(end..)?;
    }
    let pathname = rest.trim();
    if pathname.is_empty() {
        return None;
    }
    let perms = fields[1].as_bytes();
    if perms.len() < 4 || perms[3] != b's' {
        return None;
    }
    let (start_raw, end_raw) = fields[0].split_once('-')?;
    let start = u64::from_str_radix(start_raw, 16).ok()?;
    let end = u64::from_str_radix(end_raw, 16).ok()?;
    let bytes = end.checked_sub(start)?;
    let inode = fields[4].parse::<u64>().ok()?;
    if inode == 0 {
        return None;
    }
    let shared_mapping =
        classify_shared_memory_mapping(pathname).map(|(kind, name)| ParsedSharedMapping {
            kind,
            name: name.to_owned(),
            inode,
            bytes,
        });
    Some(ParsedMapEntry {
        shared_mapping,
        semaphore_name: posix_semaphore_map_name(pathname),
    })
}

fn posix_semaphore_map_name(pathname: &str) -> Option<String> {
    let path = pathname.strip_suffix(" (deleted)").unwrap_or(pathname);
    let name = path.strip_prefix("/dev/shm/sem.")?;
    if name.is_empty() || name.contains('/') {
        return None;
    }
    Some(name.to_owned())
}
