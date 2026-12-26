// test-intent: behavior
//! Section headings mount compact count badges as tokenized pills.

use std::collections::HashMap;
use std::sync::Arc;

use nsh_core::element::Root;
use nsh_core::geometry::{px, size};
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, AttributedText, Core, FontVariant, MountItem, NodeId, ViewStyle};

use super::section_heading;
use crate::theme_binding::tokens;

#[component]
fn SectionHeadingFixture() -> impl IntoElement {
    view()
        .w_full()
        .child(section_heading(|| "Performance cores".to_owned(), Some(4)))
}

#[derive(Default)]
struct Mounted {
    ids: HashMap<String, NodeId>,
    styles: HashMap<NodeId, ViewStyle>,
    texts: Vec<Arc<AttributedText>>,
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
                    MountItem::Text { text, .. } => self.texts.push(text),
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn section_heading_count_mounts_a_rounded_tokenized_tabular_badge() {
    let mut core = Core::new(ApproxTextEngine, size(px(320.0), px(120.0)));
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::of::<SectionHeadingFixture>().tokens(tokens()));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);

    let badge_id = *mounted
        .ids
        .get("nsh-section-count")
        .expect("count badge mounts with its stable test id");
    let style = mounted
        .styles
        .get(&badge_id)
        .expect("count badge emits its rendered ViewStyle");
    assert!(
        !style.background_color.is_transparent(),
        "count badge draws a tokenized pill fill: {:?}",
        style.background_color
    );
    assert!(
        style.border_radius.0 > 0.0,
        "count badge is rounded: {:?}",
        style.border_radius
    );
    assert!(
        mounted.texts.iter().any(|text| {
            text.text == "4"
                && !text.spans.is_empty()
                && text
                    .spans
                    .iter()
                    .all(|span| span.style.font_variant.has(FontVariant::TABULAR_NUMS))
        }),
        "count text renders with tabular numerals"
    );
}
