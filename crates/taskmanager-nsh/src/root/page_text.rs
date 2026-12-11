//! Root page text projections: per-page body copy over the view
//! model, list-page row text, status notes, and the selectable rows
//! for the non-table pages.

use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::observed_precise_percentage;

use crate::bridge::{ListRow, PageKind, SessionStatus, ViewModel};

pub(super) fn pct(value: Option<f32>) -> String {
    observed_precise_percentage(value)
}

pub(super) fn stats_line(model: &ViewModel) -> String {
    format!(
        "{} {} · {} {} · {} {}",
        t("common.cpu"),
        pct(model.cpu_percent),
        t("common.memory"),
        pct(model.mem_used_percent),
        t("common.up_time"),
        model
            .uptime_secs
            .map_or_else(|| "—".to_owned(), |s| s.to_string()),
    )
}

pub(super) fn header_text(model: &ViewModel) -> String {
    let mut out = format!(
        "{}: {}",
        t("common.processes"),
        model
            .total_processes
            .map_or_else(|| "—".to_owned(), |n| n.to_string())
    );
    if let Some(summary) = &model.uninterruptible_summary {
        out.push_str(&format!("\n{summary}"));
    }
    if model.rows.is_empty() {
        out.push_str(&format!(
            "\n{}",
            match model.status {
                SessionStatus::Waiting => t("status.waiting_for_snapshot").to_owned(),
                _ => t("empty.no_processes_reported").to_owned(),
            }
        ));
    }
    out
}

pub(super) fn page_body(model: &ViewModel) -> String {
    match model.page {
        PageKind::Applications => header_text(model),
        PageKind::Performance => {
            let mut out = stats_line(model);
            if !model.cpu_spark.is_empty() || !model.mem_spark.is_empty() {
                out.push_str(&format!(
                    "\n{} {}\n{} {}",
                    t("common.cpu"),
                    model.cpu_spark,
                    t("common.memory"),
                    model.mem_spark
                ));
            }
            out
        }
        PageKind::System => {
            if model.hardware_view.is_some() {
                // Graphical Hardware cards render instead of the text body.
                String::new()
            } else if model.system_body.is_empty() {
                stats_line(model)
            } else {
                model.system_body.clone()
            }
        }
        PageKind::Other => stats_line(model),
        PageKind::Services => list_text(&model.services),
        PageKind::Startup => list_text(&model.startup),
        PageKind::Users => format!(
            "{} {}\n{}",
            model.sessions.len(),
            t("users.sessions"),
            list_text(&model.sessions)
        ),
        PageKind::AppHistory => model.history_status.clone().unwrap_or_default(),
    }
}

fn list_text(rows: &[crate::bridge::ListRow]) -> String {
    if rows.is_empty() {
        return t("empty.unavailable_title").to_owned();
    }
    let mut out = String::new();
    for row in rows {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{}  {}", row.title, row.detail));
    }
    out
}

pub(super) fn note_text(model: &ViewModel) -> String {
    match model.status {
        SessionStatus::Demo => t("demo.no_host_actions").to_owned(),
        SessionStatus::Waiting => t("status.waiting_for_snapshot").to_owned(),
        SessionStatus::Failed => model.error.clone().unwrap_or_default(),
        SessionStatus::Ready => String::new(),
    }
}

pub(super) fn page_list(model: &ViewModel) -> Vec<ListRow> {
    match model.page {
        PageKind::Services => model.services.clone(),
        PageKind::Startup => model.startup.clone(),
        PageKind::Users => model.sessions.clone(),
        PageKind::AppHistory => model.history_rows.clone(),
        PageKind::Performance => {
            let mut rows = model.disk_rows.clone();
            rows.extend(model.device_rows.iter().cloned());
            rows
        }
        _ => Vec::new(),
    }
}
