// test-intent: behavior
//! The GPU VRAM composition bar track matches the shared rounded, clipped bar.

use std::collections::HashMap;

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem, NodeId, ViewStyle};

use super::{Band, GpuVramRow, Ink, composition_line};
use crate::theme_binding::tokens;

#[component]
fn GpuBarFixture() -> impl IntoElement {
    let row = GpuVramRow::bar([
        Band {
            ink: Ink::DedicatedUsed,
            bytes: 4,
        },
        Band {
            ink: Ink::DedicatedFree,
            bytes: 6,
        },
    ]);
    view()
        .w_full()
        .child(composition_line(computed(move || row.clone()), None))
}

#[derive(Default)]
struct Mounted {
    ids: HashMap<String, NodeId>,
    styles: HashMap<NodeId, ViewStyle>,
}

impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..8 {
            let Some(batch) = core.commit() else {
                break;
            };
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(name) = &props.test_id {
                            self.ids.insert(name.to_string(), id);
                        }
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.styles.insert(id, *style);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn gpu_vram_bar_track_is_rounded_and_clips_its_segments() {
    let mut core = Core::new(ApproxTextEngine, size(px(420.0), px(120.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::of::<GpuBarFixture>().tokens(tokens()));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);

    assert!(mounted.ids.contains_key("nsh-gpu-vram-composition-bar"));
    let track_id = *mounted
        .ids
        .get("nsh-gpu-vram-composition-bar-track")
        .expect("GPU composition bar track mounts");
    let style = mounted
        .styles
        .get(&track_id)
        .expect("GPU composition bar track emits its rendered ViewStyle");
    assert!(
        style.border_radius.0 > 0.0,
        "GPU composition track is fully rounded: {:?}",
        style.border_radius
    );
    assert!(
        style.overflow_hidden,
        "GPU composition track clips band ends to the rounded corners"
    );
    assert!(
        !style.background_color.is_transparent(),
        "GPU composition track keeps the tokenized muted track fill"
    );
}
