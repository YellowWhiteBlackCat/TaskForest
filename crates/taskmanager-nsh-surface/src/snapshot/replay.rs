//! Cell-budget adapter for the shared Performance replay scene.

use taskmanager_application::i18n::t;

use super::cells::wrap;
use super::{Frame, FrameRow};
use crate::bridge::ViewModel;
use crate::ui::performance::replay::{ReplayCell, ReplayPart, cell_controls};

impl Frame {
    pub(super) fn performance_replay(&mut self, vm: &ViewModel, offset: usize) -> bool {
        let model = &vm.performance_replay;
        let width = self.width;
        let visual = |row: ReplayCell, document| FrameRow {
            text: row.text(model, width).trim_end().to_owned(),
            target: None,
            document,
            chart: None,
            system: None,
            boot: None,
            service: None,
            smart: None,
            gpu_vram: None,
            directory: None,
            replay: Some(row),
        };
        let controls = cell_controls(model, width);
        if !model.is_replay() {
            if self.remaining() > 1 {
                if let Some(buttons) = controls.into_iter().next() {
                    self.rows.push(visual(buttons, false));
                } else if let Some(text) = model.startup_notice() {
                    self.rows.push(visual(
                        ReplayCell::Notice {
                            text,
                            warning: false,
                        },
                        false,
                    ));
                }
            }
            return false;
        }

        // Keep the terminal's real Back/period buttons pinned where they
        // fit. Shorter frames keep at least one document row; the shell's
        // scoped keys can still change range and refresh if needed.
        let buttons = self.remaining().saturating_sub(1);
        self.rows.extend(
            controls
                .into_iter()
                .take(buttons)
                .map(|row| visual(row, false)),
        );
        let notices = [
            (model.status(), model.read_failed()),
            (model.retained_notice(), false),
            (model.playback_status_text(), false),
            (Some(t("perf.replay.title").to_owned()), false),
            (model.loaded_at(), false),
        ];
        let notes = notices.into_iter().flat_map(|(note, warning)| {
            note.into_iter()
                .flat_map(move |text| wrap(&text, width).collect::<Vec<_>>())
                .map(move |text| ReplayCell::Notice { text, warning })
        });
        let series = model.cards.iter().enumerate().flat_map(|(index, card)| {
            [ReplayPart::Title, ReplayPart::Summary, ReplayPart::Trace]
                .into_iter()
                .filter(move |part| *part != ReplayPart::Trace || card.peak.is_some())
                .map(move |part| ReplayCell::Series { index, part })
        });
        // Plan the inexpensive identities, then format only the viewport.
        // Scrolling a 7d document never re-tessellates every earlier graph.
        let document: Vec<_> = notes.chain(series).collect();
        let rows = self.remaining();
        self.offset = offset.min(document.len().saturating_sub(rows));
        self.rows.extend(
            document
                .into_iter()
                .skip(self.offset)
                .take(rows)
                .map(|row| visual(row, true)),
        );
        true
    }
}
