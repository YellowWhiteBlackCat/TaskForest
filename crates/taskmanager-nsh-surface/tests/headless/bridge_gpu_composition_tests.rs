// test-intent: behavior
//! GPU VRAM composition uses the complete owner pairs, keeps measured zero,
//! and is visible through the shared cell document.

use taskforest_core::core::metrics::{GpuMetrics, GpuScalarObservations, ScalarObservation};
use taskforest_core::core::units::BYTES_PER_MIB;
use taskmanager_application::i18n::{Language, with_language};
use taskmanager_application::{AppAction, AppPage};
use taskmanager_shell::fixture::{ProjectionSeedFact, seed_projection_fact};

use crate::bridge::Session;
use crate::snapshot::body_rows_at;
use crate::ui::performance::gpu_composition::cell_gpu_vram_rows;

const AT: u64 = 1_700_000_000_000;
const GIB: u64 = 1024 * BYTES_PER_MIB;

fn available(value: u64) -> ScalarObservation<u64> {
    ScalarObservation::available(value, AT)
}

fn complete_gpu() -> GpuMetrics {
    GpuMetrics::from_observations(GpuScalarObservations {
        dedicated_vram_used_bytes: available(25 * GIB),
        dedicated_vram_total_bytes: available(100 * GIB),
        shared_vram_used_bytes: available(50 * GIB),
        shared_vram_total_bytes: available(100 * GIB),
        memory_used_bytes: available(90 * GIB),
        memory_total_bytes: available(250 * GIB),
        ..Default::default()
    })
}

#[test]
fn complete_owner_pairs_project_used_free_and_residual_other() {
    let gpu = complete_gpu();
    let composition = super::gpu_vram_composition(&gpu).expect("complete GPU pairs");
    assert_eq!(composition.dedicated_used, 25 * GIB);
    assert_eq!(composition.dedicated_free, 75 * GIB);
    assert_eq!(composition.shared_used, 50 * GIB);
    assert_eq!(composition.shared_free, 50 * GIB);
    assert_eq!(composition.total_used, 75 * GIB);
    assert_eq!(composition.total_capacity, 200 * GIB);
    assert_eq!(composition.total_free, 125 * GIB);
    assert_eq!(
        composition.other,
        Some(super::GpuVramOther {
            used: 15 * GIB,
            total: 50 * GIB,
            free: 35 * GIB,
        })
    );
}

#[test]
fn missing_family_withholds_the_card_but_measured_zero_is_kept() {
    let zero = GpuMetrics::from_observations(GpuScalarObservations {
        dedicated_vram_used_bytes: available(0),
        dedicated_vram_total_bytes: available(8 * GIB),
        ..Default::default()
    });
    assert!(
        super::gpu_vram_composition(&zero).is_none(),
        "missing shared pair must not become a free shared bucket"
    );
    let complete = GpuMetrics::from_observations(GpuScalarObservations {
        dedicated_vram_used_bytes: available(0),
        dedicated_vram_total_bytes: available(8 * GIB),
        shared_vram_used_bytes: available(0),
        shared_vram_total_bytes: available(0),
        ..Default::default()
    });
    let composition = super::gpu_vram_composition(&complete).expect("dedicated zero is measured");
    assert_eq!(composition.dedicated_used, 0);
    assert_eq!(composition.total_free, 8 * GIB);
}

#[test]
fn gpu_composition_is_consumed_by_the_shared_terminal_document() {
    // The host locale owns the copy; the assertions below name the English
    // catalog, so the test pins it instead of following the machine.
    with_language(Language::En, || {
        let mut session = Session::demo();
        session.act(AppAction::SelectPage(AppPage::Performance));
        let mut snapshot = session
            .shell
            .projection()
            .snapshot
            .clone()
            .expect("demo snapshot");
        snapshot.gpu[0] = complete_gpu();
        snapshot.gpu[0].device_id = "fixture-gpu".to_owned();
        seed_projection_fact(
            &mut session.shell,
            ProjectionSeedFact::Snapshot(Box::new(Some(snapshot))),
        );
        session.select_device("gpu:fixture-gpu");
        let view = session.view_model();
        let rows = cell_gpu_vram_rows(&view, 48);
        assert!(rows.iter().any(|row| row.text().contains("VRAM")));
        assert!(rows.iter().any(|row| row.text().contains("Other")));
        let bar = rows
            .iter()
            .find(|row| row.text().chars().any(|cell| matches!(cell, '█' | '░')))
            .expect("shared cell document exposes the composition bar");
        assert_eq!(bar.text().chars().count(), 48);
        assert!(bar.text().contains('█'));
        assert!(bar.text().contains('░'));
        // The composition card follows the device navigation and the detail
        // header, so the terminal viewport has to be tall enough to hold it.
        let body = body_rows_at(&view, 48, 24, 0).0;
        assert!(body.iter().any(|row| row.gpu_vram.is_some()));
        assert!(body.iter().any(|row| {
            row.gpu_vram
                .as_ref()
                .is_some_and(|gpu| gpu.text().contains('█'))
        }));
        assert!(body.iter().all(|row| row.text.chars().count() <= 48));
    })
}
