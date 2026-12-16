//! The existing owner sample, plus a cross-page open-files example for --demo.

use taskforest_core::core::process::FrozenProcessIdentity;
use taskforest_core::core::process_telemetry::{OpenFileEntry, OpenFileKind};
use taskmanager_shell::ShellApp;
use taskmanager_shell::fixture::process_insights::{
    process_insights_projection_from_snapshot, process_insights_snapshot,
};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

pub(super) fn seed(shell: &mut ShellApp, target: FrozenProcessIdentity) {
    let mut source = process_insights_snapshot();
    let start = source.open_files.entries.len() as u32 + 1;
    source.open_files.entries.extend((start..=205).map(|index| {
        OpenFileEntry::new(
            index + 32,
            OpenFileKind::File,
            Some(format!("/demo/taskforest/file-{index:04}.log")),
            false,
        )
    }));
    let projection = process_insights_projection_from_snapshot(target, source);
    seed_projection_fact(
        shell,
        ProjectionSeedFact::ProcessInsights(Box::new(projection)),
    );
}
