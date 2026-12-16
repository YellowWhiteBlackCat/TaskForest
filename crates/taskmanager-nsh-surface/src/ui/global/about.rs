//! Product identity and explicit, host-acknowledged About affordances.

use nsh_base::theme;
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_assets::product::{LICENSE_SPDX, NSH_NAME, REPOSITORY_URL};
use taskmanager_assets::product_logo_svg;
use taskmanager_shell::presentation::about::metadata;
use taskmanager_theme::tokens::{FONT_WEIGHT_HEADER, SPACE_8, SPACE_12};

use super::{CopyOutcome, Document, GlobalLayout};
use crate::bridge::GlobalAction;

impl Document {
    pub(super) fn about<Copy: Fn(String, Signal<Option<CopyOutcome>>) + 'static>(
        &self,
        copy: Copy,
    ) -> impl IntoElement + use<Copy> {
        let metadata = metadata(env!("CARGO_PKG_VERSION"), LICENSE_SPDX, REPOSITORY_URL);
        let copy_text = metadata.details_text();
        let answer: Signal<Option<CopyOutcome>> = signal(None);
        let name = self
            .column()
            .child(
                self.label(format!("{} ({NSH_NAME})", metadata.name), false)
                    .font_weight(FontWeight(FONT_WEIGHT_HEADER.0 as u16)),
            )
            .child(self.label(metadata.description.to_owned(), true));
        let mut brand = view().min_w_0().items_center();
        if let GlobalLayout::Points(metrics) = self.layout {
            brand = brand.flex_row().gap(px(SPACE_12.0)).child(
                image(ImageSrc::svg_markup(product_logo_svg()))
                    .size(move || metrics.get().control + px(SPACE_8.0))
                    .flex_shrink_0(),
            );
        }
        let info = [
            ("about.version", metadata.version),
            ("about.license", metadata.license),
            ("about.repository", metadata.repository),
        ];
        let mut body = self.column().test_id("nsh-about").child(brand.child(name));
        for (label, value) in info {
            body = body.child(
                self.label(format!("{}: {value}", t(label)), false)
                    .test_id(label),
            );
        }
        let doc = self.clone();
        let feedback_doc = self.clone();
        let repository = self.model.repository;
        body.child(
            self.controls()
                .child(self.action(
                    "nsh-about-system",
                    "about.system_information",
                    GlobalAction::SystemInformation,
                ))
                .child(self.button(
                    "nsh-about-copy",
                    t("about.copy_details").to_owned(),
                    move || {
                        answer.set(None);
                        copy(copy_text.clone(), answer);
                    },
                ))
                .child(when(
                    move || repository.get(),
                    move || {
                        doc.action(
                            "nsh-about-repository",
                            "about.open_repository",
                            GlobalAction::Repository,
                        )
                    },
                )),
        )
        .child(dynamic(move || {
            answer.get().map(|outcome| {
                feedback_doc
                    .label(t(outcome.key()).to_owned(), true)
                    .test_id("nsh-about-copy-feedback")
                    .text_color(move || {
                        if outcome == CopyOutcome::Failed {
                            theme().destructive
                        } else {
                            theme().foreground
                        }
                    })
            })
        }))
    }
}
