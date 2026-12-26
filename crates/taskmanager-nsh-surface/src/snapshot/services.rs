//! Cell layout for the shared Services table. Column order, headings,
//! typed status and provider notices all come from the NSH bridge.

use taskmanager_application::i18n::t;
use unicode_width::UnicodeWidthStr;

use super::cells::{padded, wrap};
use super::{Frame, viewport};
use crate::bridge::{ListRow, ServiceColumn, ServiceFilter, ViewModel};

impl Frame {
    pub(super) fn services(&mut self, model: &ViewModel) {
        let rows = &model.services;
        let reserve = if rows.is_empty() { 0 } else { 2 };
        let feedback = model.service_controls.feedback.as_deref();
        let source_reserve = reserve + usize::from(feedback.is_some());
        if let Some(source) = &model.services_source
            && self.remaining() > source_reserve
        {
            self.line(source.title);
            for detail in &source.details {
                service_notice(self, detail, source_reserve);
            }
        }
        if let Some(empty) = model.services_empty {
            if let Some(feedback) = feedback {
                let empty_reserve =
                    usize::from(model.services_source.is_none() && self.remaining() > 1);
                service_notice(self, feedback, empty_reserve);
            }
            if model.services_source.is_none() {
                self.line(empty);
            }
            return;
        }
        if let Some(feedback) = model
            .service_controls
            .feedback
            .as_deref()
            .or(model.service_controls.notice())
        {
            service_notice(self, feedback, reserve);
        }
        if self.remaining() > reserve
            && let Some(filter) = ServiceFilter::ALL.into_iter().find(|filter| {
                *filter != ServiceFilter::All && filter.id_str() == model.service_filter
            })
        {
            self.line(t(filter.label_key()));
        }
        let page = model.list_page;
        if (page.has_previous() || page.has_next()) && self.remaining() > reserve {
            self.line(format!("{}–{}/{}", page.start + 1, page.end(), page.total));
        }

        let headings = ServiceColumn::ALL.map(|column| column.heading(model.service_sort));
        let widths = service_widths(rows, &headings, self.width);
        let cells = |values: [&str; 3]| {
            values
                .into_iter()
                .zip(widths)
                .filter(|(_, width)| *width != 0)
                .map(|(value, width)| padded(value, width, false))
                .collect::<Vec<_>>()
                .join("  ")
        };
        if self.remaining() > 1 {
            self.line(format!(
                "  {}",
                cells(headings.each_ref().map(String::as_str))
            ));
        }
        for index in viewport(rows.len(), Some(model.list_cursor), self.remaining()) {
            let marker = if model.list_cursor == index {
                '▸'
            } else {
                ' '
            };
            let values = ServiceColumn::ALL.map(|column| column.value(&rows[index]));
            self.push(&format!("{marker} {}", cells(values)), Some(index));
        }
    }
}

fn service_notice(frame: &mut Frame, notice: &str, reserve: usize) {
    let budget = frame.remaining().saturating_sub(reserve);
    for line in wrap(notice, frame.width).take(budget) {
        frame.line(line);
    }
}

fn service_widths(rows: &[ListRow], headings: &[String; 3], width: usize) -> [usize; 3] {
    let available = width.saturating_sub(2);
    let measure = |column: ServiceColumn, heading: &str| {
        rows.iter()
            .map(|row| column.value(row).width())
            .fold(heading.width(), usize::max)
    };
    let status = measure(ServiceColumn::Status, &headings[0]);
    let name = measure(ServiceColumn::Name, &headings[1]);
    let rest = available.saturating_sub(status + 2);
    // Critical narrow viewports reserve the name and status ahead of
    // description. These breakpoints derive from measured display cells.
    if rest < status {
        [0, available, 0]
    } else if rest > name + status + 2 {
        [status, name, rest - name - 2]
    } else if rest >= status.saturating_mul(2) + 2 {
        [status, rest - status - 2, status]
    } else {
        [status, rest, 0]
    }
}
