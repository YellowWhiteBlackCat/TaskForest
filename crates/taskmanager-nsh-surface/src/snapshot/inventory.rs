//! Render Startup and Users cells over the same typed column descriptors
//! and pointer targets the desktop binds. Compact widths retain identity.

use taskmanager_shell::StartupStatusFilter;
use unicode_width::UnicodeWidthStr;

use super::cells::{padded, wrap};
use super::{Frame, viewport};
use crate::bridge::{InventoryColumn, ListRow, PageKind, ViewModel};

impl Frame {
    pub(super) fn inventory(&mut self, model: &ViewModel) {
        let (rows, notice, status) = match model.page {
            PageKind::Startup => (
                &model.startup,
                model.startup_source_notice.as_deref(),
                model.startup_status_line.as_str(),
            ),
            PageKind::Users => (
                &model.sessions,
                model.sessions_source_notice.as_deref(),
                model
                    .inventory_controls
                    .receipt_or_notice()
                    .unwrap_or(&model.session_status_line),
            ),
            _ => return,
        };
        let reserve = if rows.is_empty() { 0 } else { 2 };
        let feedback = model.inventory_controls.feedback.as_deref();
        if let Some(notice) = notice {
            let budget = self
                .remaining()
                .saturating_sub(reserve + usize::from(feedback.is_some()))
                .min(3);
            let width = self.width;
            for line in notice
                .lines()
                .flat_map(|line| wrap(line, width))
                .take(budget)
            {
                self.line(line);
            }
        }
        if let Some(empty) = &model.inventory_empty {
            if let Some(feedback) = feedback {
                self.line(feedback);
            }
            if notice.is_none() {
                self.line(empty);
            }
            if model.page == PageKind::Startup
                && let Some(evidence) = &model.startup_evidence
            {
                self.line(evidence.caption());
            }
            self.boot_tail(model, 0);
            return;
        }
        if self.remaining() > reserve && !status.is_empty() {
            self.line(status);
        }
        if model.page == PageKind::Startup
            && self.remaining() > reserve
            && let Some(filter) = StartupStatusFilter::ALL.into_iter().find(|filter| {
                *filter != StartupStatusFilter::All && filter.key() == model.startup_filter
            })
        {
            self.line(filter.label());
        }
        let preview = if model.page == PageKind::Startup
            && self.remaining() > reserve
            && let Some(title) = model.startup_boot_title()
        {
            self.line(title);
            if self.remaining() > reserve
                && let Some(segment) = model.startup_boot_segments.first()
            {
                self.line(segment.text());
                1
            } else {
                0
            }
        } else if model.page == PageKind::Startup
            && self.remaining() > reserve
            && let Some(evidence) = &model.startup_evidence
        {
            self.line(evidence.caption());
            0
        } else {
            0
        };
        let page = model.list_page;
        if (page.has_previous() || page.has_next()) && self.remaining() > reserve {
            self.line(format!("{}–{}/{}", page.start + 1, page.end(), page.total));
        }

        let columns = InventoryColumn::for_page(model.page);
        let widths = ColumnWidths::measure(rows, columns, model, self.width);
        if self.remaining() > 1 {
            self.line(format!(
                "  {}",
                widths.cells(|column| column.heading(model.inventory_sort))
            ));
        }
        for index in viewport(rows.len(), Some(model.list_cursor), self.remaining()) {
            let marker = if model.list_cursor == index {
                '▸'
            } else {
                ' '
            };
            let cells = widths.cells(|column| column.value(&rows[index]));
            self.push(&format!("{marker} {cells}"), Some(index));
        }
        self.boot_tail(model, preview);
    }

    fn boot_tail(&mut self, model: &ViewModel, preview: usize) {
        if model.page != PageKind::Startup {
            return;
        }
        for segment in model
            .startup_boot_segments
            .iter()
            .skip(preview)
            .take(self.remaining())
        {
            self.line(segment.text());
        }
        for line in model.startup_boot_lines.iter().take(self.remaining()) {
            self.line(line);
        }
    }
}

struct ColumnWidths(Vec<(InventoryColumn, usize)>);

impl ColumnWidths {
    fn measure(
        rows: &[ListRow],
        columns: &[InventoryColumn],
        model: &ViewModel,
        width: usize,
    ) -> Self {
        let available = width.saturating_sub(2); // row marker
        let mut widths: Vec<_> = columns
            .iter()
            .copied()
            .map(|col| {
                let heading = col.heading(model.inventory_sort).width();
                let natural = rows
                    .iter()
                    .map(|row| col.value(row).width())
                    .fold(heading, usize::max);
                (col, heading, natural)
            })
            .collect();
        let cost = |widths: &[(InventoryColumn, usize, usize)]| {
            widths.iter().map(|(_, heading, _)| heading).sum::<usize>()
                + 2 * widths.len().saturating_sub(1)
        };
        while widths.len() > 2 && cost(&widths) > available {
            widths.pop();
        }
        if cost(&widths) > available {
            return Self(
                widths
                    .get(1)
                    .map(|choice| vec![(choice.0, available)])
                    .unwrap_or_default(),
            );
        }
        let mut slack = available.saturating_sub(cost(&widths));
        // Give the two identity columns useful width before secondary data.
        // When all headings fit the frame, no column is withheld.
        Self(
            widths
                .into_iter()
                .map(|(col, heading, natural)| {
                    let extra = natural.saturating_sub(heading).min(slack);
                    slack -= extra;
                    (col, heading + extra)
                })
                .collect(),
        )
    }

    fn cells<V: AsRef<str>>(&self, value: impl Fn(InventoryColumn) -> V) -> String {
        self.0
            .iter()
            .map(|&(column, width)| padded(value(column).as_ref(), width, false))
            .collect::<Vec<_>>()
            .join("  ")
    }
}
