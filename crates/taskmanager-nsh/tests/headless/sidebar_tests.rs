// test-intent: behavior
//! Device-rail family glyphs and row geometry.
//!
//! The rail paints ONE glyph per hardware family (ADR-063: `IconId` owns the
//! semantics), so every device of a family wears the same mark, and the row
//! spends a bounded pitch so the whole device list fits the rail.

use super::DeviceFamily;
use super::rail;
use taskmanager_ui_contract::IconId;

/// Every device of one family shares the same glyph: the family, not the
/// device, decides the mark.
#[test]
fn every_device_of_one_family_wears_the_same_glyph() {
    let disks = ["disk:nvme0n1", "disk:sda", "disk:disk:demo:nvme0"];
    let first = DeviceFamily::of(disks[0]).icon();
    for key in disks {
        assert_eq!(DeviceFamily::of(key), DeviceFamily::Disk, "{key}");
        assert_eq!(DeviceFamily::of(key).icon(), first, "{key}");
    }
    let links = ["network:wlan0", "network:enp0s3", "network:lo"];
    let first = DeviceFamily::of(links[0]).icon();
    for key in links {
        assert_eq!(DeviceFamily::of(key), DeviceFamily::Network, "{key}");
        assert_eq!(DeviceFamily::of(key).icon(), first, "{key}");
    }
    for key in ["gpu:gpu:demo:xe", "gpu:card1"] {
        assert_eq!(DeviceFamily::of(key), DeviceFamily::Gpu, "{key}");
        assert_eq!(DeviceFamily::of(key).icon(), IconId::Gpu, "{key}");
    }
}

/// The aggregate channels resolve by their bare key to the same family glyph
/// a suffixed identity would get.
#[test]
fn aggregate_channels_resolve_by_bare_key() {
    assert_eq!(DeviceFamily::of("cpu").icon(), IconId::Cpu);
    assert_eq!(DeviceFamily::of("memory").icon(), IconId::Memory);
    assert_eq!(DeviceFamily::of("cpu"), DeviceFamily::of("cpu:0"));
    assert_eq!(DeviceFamily::of("memory"), DeviceFamily::of("memory:0"));
}

/// The dynamic health channels keep the Health glyph the GPUI reference
/// paints, and an unknown device keeps the process fallback.
#[test]
fn health_and_unknown_devices_keep_their_fallback_glyphs() {
    assert_eq!(DeviceFamily::of("battery:BAT0").icon(), IconId::Health);
    assert_eq!(DeviceFamily::of("fan:cpu_fan").icon(), IconId::Health);
    assert_eq!(DeviceFamily::of("other:unknown"), DeviceFamily::Unknown);
    assert_eq!(DeviceFamily::of("other:unknown").icon(), IconId::Process);
}

/// Every family glyph is a distinct semantic id, except the two dynamic
/// health channels the reference deliberately folds into Health.
#[test]
fn family_glyphs_do_not_collide_by_accident() {
    let families = [
        DeviceFamily::Cpu,
        DeviceFamily::Memory,
        DeviceFamily::Disk,
        DeviceFamily::Network,
        DeviceFamily::Gpu,
        DeviceFamily::Health,
        DeviceFamily::Unknown,
    ];
    for (index, left) in families.iter().enumerate() {
        for right in &families[index + 1..] {
            assert_ne!(
                left.icon(),
                right.icon(),
                "{left:?} and {right:?} share a glyph"
            );
        }
    }
}

/// The vertical pitch two consecutive rows take: the row's budget plus the
/// gap between rows.
fn row_pitch() -> f32 {
    rail::row_height() + rail::ROW_GAP
}

/// How many rows a list viewport of `height` points holds: `n` rows occupy
/// `n * row_height + (n - 1) * ROW_GAP`, so the gap after the last row is
/// not spent.
fn rows_that_fit(height: f32) -> usize {
    if height <= 0.0 {
        return 0;
    }
    let capacity = (height + rail::ROW_GAP) / row_pitch();
    if capacity <= 0.0 {
        0
    } else {
        capacity as usize
    }
}

/// A rail of a real desktop height holds the reference's seven devices at
/// the pitch the renderer spends, so a machine with a processor, its memory,
/// several drives and links, and a GPU shows every row without scrolling.
#[test]
fn seven_devices_fit_the_rail_without_scrolling() {
    // The Performance rail's list viewport at a 780-point window: the page
    // header, the rail's own heading and the page's status band leave this
    // much for the rows (measured from the NSH capture at the same height).
    let list_viewport = 544.0;
    assert!(
        rows_that_fit(list_viewport) >= 7,
        "a {list_viewport}pt rail holds only {} rows at a {}pt pitch",
        rows_that_fit(list_viewport),
        row_pitch()
    );
}

/// The pitch is a real reduction: the row is denser than the three-line row
/// the rail used to spend, so the rail's capacity rose rather than shrank.
#[test]
fn the_row_pitch_stays_within_its_budget() {
    // 52 points of content plus the 4-point gap: at or under the GPUI
    // reference's ~62pt row, with a tighter line ladder. A row that grows
    // past this fails the "all devices fit" claim on the reference rail.
    assert!(
        row_pitch() <= 60.0,
        "row pitch {}pt exceeds the rail budget",
        row_pitch()
    );
    assert_eq!(
        row_pitch(),
        rail::row_height() + rail::ROW_GAP,
        "the pitch is the row plus the gap between rows"
    );
}

/// The thumbnail stays proportional and readable: a wide, short box would
/// flatten the waveform into a hairline, and a narrow one would waste the
/// row's height. Its thin-wave, faint-grid painting is asserted in
/// `sidebar_spark_tests.rs`; the thumbnail's own extent never grows the row.
#[test]
fn the_thumbnail_keeps_a_readable_proportion() {
    let ratio = rail::THUMB_WIDTH / rail::THUMB_HEIGHT;
    assert!(
        (1.2..=2.0).contains(&ratio),
        "the thumbnail's {ratio} proportion is not readable"
    );
    assert!(
        rail::THUMB_HEIGHT <= rail::row_height(),
        "the thumbnail is taller than the row it sits in"
    );
    assert_eq!(rail::THUMB_WIDTH, 46.0);
    assert_eq!(rail::THUMB_HEIGHT, 28.0);
    assert_eq!(
        rail::row_height(),
        52.0,
        "the row budget grew to make room for the thumbnail"
    );
}
