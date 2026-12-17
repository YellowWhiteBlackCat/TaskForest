//! Cell-budgeted projection of the shared SMART detail component.

use unicode_width::UnicodeWidthStr;

use super::{Frame, FrameRow};
use crate::bridge::{SmartAction, SmartDetails, ViewModel};
use crate::ui::performance::smart::SmartRow;

fn visual(row: SmartRow, document: bool) -> FrameRow {
    FrameRow {
        text: row.copy(),
        target: None,
        document,
        chart: None,
        system: None,
        replay: None,
        boot: None,
        smart: Some(row),
        service: None,
        gpu_vram: None,
        directory: None,
    }
}

impl Frame {
    pub(super) fn smart_entry(&mut self, view: &ViewModel) {
        if self.remaining() > 2
            && let Some(lease) = view.smart_entry.as_ref()
            && let Some(row) = SmartRow::entry_cell(lease, self.width)
        {
            self.rows.push(visual(row, false));
        }
    }

    pub(super) fn smart_details(&mut self, details: &SmartDetails, offset: usize) {
        let close = SmartRow::Action(SmartAction::Close);
        if self.remaining() >= 2 && close.copy().width() <= self.width {
            self.rows.push(visual(close, false));
        }
        self.document_rows(
            SmartRow::document_cells(details, self.width)
                .into_iter()
                .map(|row| visual(row, true)),
            offset,
        );
    }
}
