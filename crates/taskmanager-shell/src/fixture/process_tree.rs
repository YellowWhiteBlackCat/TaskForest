//! One multi-level tree for normal frozen-closure capture and behavior checks.

use crate::fixture::{ProjectionSeedFact, seed_projection_fact};
use crate::{ProcessRowId, ShellApp};
use taskforest_core::core::ScalarObservation;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::process::{
    ContainerMetadata, ContainerRuntime, ProcessApplicationIdentity, ProcessItem, ProcessLiveKey,
    ProcessMetadataObservation, ProcessMetadataObservations, ProcessOwner, ProcessOwnerIdentity,
    ProcessScalarObservations,
};

pub fn append_process_tree(processes: &mut Vec<ProcessItem>) {
    processes.retain(|process| !(90_000..=90_006).contains(&process.pid));
    for offset in 0..=6 {
        let mut process = ProcessItem::new(
            90_000 + offset,
            if offset == 0 {
                "capture-app".to_owned()
            } else {
                format!("capture-worker-{offset}")
            },
        );
        process.parent_pid = match offset {
            0 => None,
            1 | 2 => Some(90_000),
            _ => Some(90_000 + offset - 2),
        };
        process.apply_scalar_observations(ProcessScalarObservations {
            start_token: ScalarObservation::available(9_000_000 + u64::from(offset), 1),
            ..Default::default()
        });
        processes.push(process);
    }
}

pub fn seed_shell_process_tree(shell: &mut ShellApp) -> Option<ProcessLiveKey> {
    let mut processes = shell
        .projection()
        .processes
        .as_deref()
        .cloned()
        .unwrap_or_default();
    append_process_tree(&mut processes);
    let root = processes
        .iter()
        .find(|process| process.pid == 90_000)?
        .clone();
    let identity = ProcessLiveKey::from_process(&root)?;
    seed_projection_fact(shell, ProjectionSeedFact::Processes(Some(processes)));
    shell.set_row_selection(ProcessRowId::from_process(&root), Some(&root));
    Some(identity)
}

/// Seed the Applications aggregate capture with one typed permission failure.
///
/// The seven process rows share one verified application identity so all four
/// frontends render the same category and application totals. Six members
/// carry current CPU/memory values; one reports a permission failure, making
/// both aggregate cells visibly partial while retaining current coverage.
pub fn seed_shell_process_tree_with_partial_aggregate(
    shell: &mut ShellApp,
) -> Option<ProcessLiveKey> {
    let application =
        ProcessApplicationIdentity::new("org.taskforest.capture", "Capture Browser", None)?;
    let root = seed_shell_process_tree(shell)?;
    let mut processes = shell.projection().processes.as_deref()?.to_vec();
    let mut seeded = 0;
    for process in processes
        .iter_mut()
        .filter(|process| (90_000..=90_006).contains(&process.pid))
    {
        let offset = usize::try_from(process.pid - 90_000).ok()?;
        let cpu = [18.0, 12.5, 7.5, 4.0, 2.0, 1.0, 0.5][offset];
        let memory = [512, 128, 64, 32, 16, 8, 4][offset] * 1024 * 1024;
        let unavailable = offset == 2;
        let mut scalars = *process.scalar_observations();
        scalars.cpu_percentage = if unavailable {
            ScalarObservation::unavailable(FailureKind::PermissionDenied)
        } else {
            ScalarObservation::available(cpu, 1)
        };
        scalars.memory_bytes = if unavailable {
            ScalarObservation::unavailable(FailureKind::PermissionDenied)
        } else {
            ScalarObservation::available(memory, 1)
        };
        process.apply_scalar_observations(scalars);
        process.apply_application_identity(ProcessMetadataObservation::available(
            application.clone(),
            1,
        ));
        seeded += 1;
    }
    if seeded != 7 {
        return None;
    }
    seed_projection_fact(shell, ProjectionSeedFact::Processes(Some(processes)));
    Some(root)
}

/// Seed two container groups plus one host process for the container capture.
///
/// The host row has an **absent** container observation, so the shared fold
/// must render it outside every bucket instead of inventing a runtime.
/// The container-group rows themselves, for frontends that own their process
/// buffer instead of seeding a whole `ShellApp`.
#[must_use]
pub fn container_group_processes() -> Vec<ProcessItem> {
    const DOCKER_PID: u32 = 93_701;
    const PODMAN_PID: u32 = 93_711;
    const HOST_PID: u32 = 93_721;
    let docker = ContainerMetadata::new(
        ContainerRuntime::Docker,
        "9f2c1d4e8a7b6c5d4e3f2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b2c1d",
    )
    .with_name("taskforest-web");
    let podman = ContainerMetadata::new(
        ContainerRuntime::Podman,
        "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809",
    )
    .with_name("taskforest-db");

    let mut processes = Vec::with_capacity(5);
    for (pid, name, cpu, memory, container) in [
        (
            DOCKER_PID,
            "capture-web",
            21.5,
            512 * 1024 * 1024,
            Some(&docker),
        ),
        (
            DOCKER_PID + 1,
            "capture-worker",
            8.0,
            256 * 1024 * 1024,
            Some(&docker),
        ),
        (
            PODMAN_PID,
            "capture-postgres",
            4.5,
            384 * 1024 * 1024,
            Some(&podman),
        ),
        (
            PODMAN_PID + 1,
            "capture-redis",
            1.5,
            64 * 1024 * 1024,
            Some(&podman),
        ),
        (
            HOST_PID,
            "capture-host-agent",
            12.0,
            128 * 1024 * 1024,
            None,
        ),
    ] {
        let mut process = ProcessItem::new(pid, name);
        process.cmdline = format!("/usr/bin/{name}");
        process.status = "Running".into();
        process.apply_scalar_observations(ProcessScalarObservations {
            start_token: ScalarObservation::available(9_370_000 + u64::from(pid), 1),
            cpu_percentage: ScalarObservation::available(cpu, 1),
            memory_bytes: ScalarObservation::available(memory, 1),
            memory_pss_bytes: ScalarObservation::available(memory / 2, 1),
            threads: ScalarObservation::available(4, 1),
            ..ProcessScalarObservations::default()
        });
        process.apply_metadata_observations(ProcessMetadataObservations::current_with_container(
            ProcessOwner {
                identity: ProcessOwnerIdentity::Opaque("capture-user".to_owned()),
                label: None,
            },
            None,
            container.cloned(),
            1,
        ));
        processes.push(process);
    }
    processes
}

/// Seed two container groups plus one host process for the container capture.
///
/// The host row has an **absent** container observation, so the shared fold
/// must render it outside every bucket instead of inventing a runtime.
pub fn seed_shell_container_groups(shell: &mut ShellApp) -> Option<ProcessLiveKey> {
    const DOCKER_PID: u32 = 93_701;
    const PODMAN_PID: u32 = 93_711;
    const HOST_PID: u32 = 93_721;
    let mut processes = shell
        .projection()
        .processes
        .as_deref()
        .cloned()
        .unwrap_or_default();
    processes.retain(|process| {
        !(DOCKER_PID..DOCKER_PID.saturating_add(3)).contains(&process.pid)
            && !(PODMAN_PID..PODMAN_PID.saturating_add(2)).contains(&process.pid)
            && process.pid != HOST_PID
    });
    processes.extend(container_group_processes());

    let root = processes
        .iter()
        .find(|process| process.pid == DOCKER_PID)?
        .clone();
    seed_projection_fact(shell, ProjectionSeedFact::Processes(Some(processes)));
    ProcessLiveKey::from_process(&root)
}
