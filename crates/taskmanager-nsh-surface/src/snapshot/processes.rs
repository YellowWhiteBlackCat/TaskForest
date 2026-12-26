//! Process table: prioritize identity and the hottest visible columns.
//! Never shorten a numeric fact to a misleading prefix. A whole column
//! is admitted only if the heading and all visible values fit.

use taskmanager_application::i18n::t;
use taskmanager_shell::ProcessStatusFilter;
use taskmanager_shell::presentation::MISSING_VALUE;
use unicode_width::UnicodeWidthStr;

use super::cells::{one_line, padded};
use super::{Frame, viewport};
use crate::bridge::columns::{CPU_TOKEN, NAME_TOKEN};
use crate::bridge::{ColView, ProcRow, ProcessView, SessionStatus, ViewModel};
use crate::ui::process_tree::{process_tree_name, process_tree_prefix};

impl Frame {
    pub(super) fn processes(&mut self, model: &ViewModel) {
        if model.rows.is_empty() {
            if let Some(feedback) = &model.proc_action_feedback {
                self.line(feedback);
            }
            self.line(if model.status == SessionStatus::Waiting {
                t("status.waiting_for_snapshot")
            } else if !model.search_query.is_empty() || model.proc_status_filter != "all" {
                t("proc.no_processes_match")
            } else {
                t("empty.no_processes_reported")
            });
            return;
        }
        let selected = model.rows.iter().position(|row| row.focused);
        // Keep control/copy receipts above the optional table chrome in
        // priority. A full viewport must not hide the user's own outcome.
        let feedback = model
            .proc_action_feedback
            .as_deref()
            .filter(|_| self.remaining() >= 2);
        let budget = self.remaining() - usize::from(feedback.is_some());
        let summary = budget >= 3;
        let header = budget >= 2;
        let slots = budget - usize::from(summary) - usize::from(header);
        let range = viewport(model.rows.len(), selected, slots);
        if summary {
            let start = model.process_page.start + range.start + 1;
            let end = model.process_page.start + range.end;
            let mut line = format!(
                "{} {start}–{end}/{} · {}",
                t(if model.process_view == ProcessView::Tree {
                    "proc.mode_category_tree"
                } else {
                    "common.processes"
                }),
                model.process_page.total,
                model.sort_text,
            );
            if model.process_page.selected_count > 0 {
                line.push_str(&format!(
                    " · {} {}",
                    model.process_page.selected_count,
                    t("proc.selected_mark")
                ));
            }
            if let Some(filter) = ProcessStatusFilter::ALL.into_iter().find(|filter| {
                *filter != ProcessStatusFilter::All && filter.key() == model.proc_status_filter
            }) {
                line.push_str(&format!(" · {}", filter.label()));
            }
            self.line(line);
        }
        let table = Table::measure(model, self.width);
        if header {
            self.line(table.line(None));
        }
        for index in range {
            let row = &model.rows[index];
            self.push(&table.line(Some(row)), row.target().map(|_| index));
        }
        if let Some(feedback) = feedback {
            self.line(feedback);
        }
    }
}

struct Table<'a> {
    name_width: usize,
    columns: Vec<(&'a ColView, usize)>,
}

impl<'a> Table<'a> {
    fn measure(model: &'a ViewModel, width: usize) -> Self {
        let mut available = width.saturating_sub(2); // focus and mark
        let longest = model
            .rows
            .iter()
            .map(|row| {
                // A tree label's budget includes exactly the visible
                // indentation/disclosure, not just the ungrouped name.
                // In shorter locales a category can be narrower than a
                // leaf; ignoring the prefix then clips the leaf even
                // with free cells available.
                let prefix = row
                    .tree
                    .as_ref()
                    .map_or(0, |tree| process_tree_prefix(tree, available).width());
                process_tree_name(row).width().saturating_add(prefix)
            })
            .max()
            .unwrap_or_default();
        let reserve = longest.clamp(10, 24).min((width / 3).max(8));
        let mut candidates: Vec<_> = model
            .columns
            .iter()
            .enumerate()
            .filter(|(_, col)| col.token != NAME_TOKEN)
            .collect();
        // Admit useful whole columns first, independently of paint order.
        // A narrow terminal still reserves identity and hot readouts.
        candidates.sort_by_key(|(_, col)| match col.token {
            "PID" => 0,
            CPU_TOKEN => 1,
            "Memory" => 2,
            "Status" => 3,
            "User" => 4,
            _ => 5,
        });
        let mut columns = Vec::new();
        for (index, col) in candidates {
            let cells = model
                .rows
                .iter()
                .map(|row| one_line(cell(row, col.token)).width());
            let largest = cells.fold(t(col.label_key).width(), usize::max);
            if reserve + largest + 2 <= available {
                columns.push((index, col, largest));
                available -= largest + 2;
            }
        }
        columns.sort_by_key(|(index, _, _)| *index);
        Self {
            name_width: available.min(longest.max(10)),
            columns: columns
                .into_iter()
                .map(|(_, col, width)| (col, width))
                .collect(),
        }
    }

    fn line(&self, row: Option<&ProcRow>) -> String {
        let focus = if row.is_some_and(|row| row.focused) {
            '▸'
        } else {
            ' '
        };
        let mark = if row.is_some_and(|row| row.marked) {
            '+'
        } else {
            ' '
        };
        let name = row.map_or_else(
            || t("common.name").to_owned(),
            |row| {
                let name = process_tree_name(row);
                row.tree.as_ref().map_or_else(
                    || name.clone(),
                    |tree| format!("{}{name}", process_tree_prefix(tree, self.name_width)),
                )
            },
        );
        let mut out = format!("{focus}{mark}{}", padded(&name, self.name_width, false));
        for (col, width) in &self.columns {
            let value = row.map_or_else(|| t(col.label_key), |row| cell(row, col.token));
            out.push_str("  ");
            out.push_str(&padded(value, *width, col.numeric));
        }
        out
    }
}

fn cell<'a>(row: &'a ProcRow, token: &str) -> &'a str {
    row.cells
        .iter()
        .find(|(id, _)| *id == token)
        .map_or(MISSING_VALUE, |(_, value)| value)
}
