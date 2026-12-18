//! Root page text projections: per-page body copy over the view
//! model, list-page row text, status notes, and the selectable rows
//! for the non-table pages.

use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::{
    missing_value, observed_precise_percentage, optional_duration,
};

use taskmanager_nsh_surface::bridge::{ListRow, PageKind, SessionStatus, ViewModel};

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
        optional_duration(model.uptime_secs),
    )
}

pub(super) fn header_text(model: &ViewModel) -> String {
    let mut out = format!(
        "{}: {}",
        t("common.processes"),
        model
            .total_processes
            .map_or_else(missing_value, |n| n.to_string())
    );
    if let Some(summary) = &model.uninterruptible_summary {
        out.push_str(&format!("\n{summary}"));
    }
    if model.rows.is_empty() {
        out.push_str(&format!(
            "\n{}",
            match model.status {
                SessionStatus::Waiting => model.warmup_hint().to_owned(),
                _ if !model.search_query.is_empty() || model.proc_status_filter != "all" =>
                    t("empty.no_processes_match_query").to_owned(),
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
        PageKind::System => String::new(),
        PageKind::Other => stats_line(model),
        // Rows belong to the keyed, selectable viewport. Never prepend a
        // second (unbounded, non-interactive) copy above the scroll owner.
        PageKind::Services => {
            if let Some(empty) = model.services_empty {
                if model.services_source.is_some() {
                    String::new()
                } else {
                    empty.to_owned()
                }
            } else {
                format!("{}: {}", t("svc.total"), model.list_page.total)
            }
        }
        PageKind::Startup => {
            if let Some(empty) = &model.inventory_empty {
                if model.startup_source_notice.is_some() {
                    String::new()
                } else {
                    empty.clone()
                }
            } else {
                format!("{}: {}", t("tab.startup"), model.list_page.total)
            }
        }
        PageKind::Users => {
            // GPUI keeps the session count header mounted even when the
            // provider reports no rows. Keep the same owner count and
            // lower-case noun for the NSH empty/source-notice states.
            let summary = format!("{} {}", model.list_page.total, t("users.sessions"));
            match &model.inventory_empty {
                Some(empty) if model.sessions_source_notice.is_none() => {
                    format!("{summary}\n{empty}")
                }
                _ => summary,
            }
        }
        PageKind::AppHistory => model.history.notice.clone().unwrap_or_default(),
    }
}

pub(super) fn page_list(model: &ViewModel) -> Vec<(usize, ListRow)> {
    let rows: &[ListRow] = match model.page {
        PageKind::Services => &model.services,
        PageKind::Startup => &model.startup,
        PageKind::Users => &model.sessions,
        PageKind::Performance => &model.disk_rows,
        _ => &[],
    };
    let devices: &[ListRow] = if model.page == PageKind::Performance {
        &model.device_rows
    } else {
        &[]
    };
    rows.iter().chain(devices).cloned().enumerate().collect()
}


#[cfg(test)]
mod tests {
    use super::*;
    use taskmanager_application::{AppAction, AppPage};
    use taskmanager_application::i18n::t;
    use taskmanager_nsh_surface::bridge::Session;

    #[test]
    fn users_summary_keeps_gpui_count_for_rows_and_empty_state() {
        let mut session = Session::demo();
        session.act(AppAction::SelectPage(AppPage::Users));
        let model = session.view_model();
        assert_eq!(
            page_body(&model),
            format!("{} {}", model.list_page.total, t("users.sessions"))
        );

        let mut empty = model.clone();
        empty.sessions.clear();
        empty.list_page.total = 0;
        empty.list_cursor = usize::MAX;
        empty.inventory_empty = Some(t("users.no_sessions").to_owned());
        empty.sessions_source_notice = None;
        let body = page_body(&empty);
        assert!(body.starts_with(&format!("0 {}", t("users.sessions"))));
        assert!(body.contains(t("users.no_sessions")));

        empty.sessions_source_notice = Some("session provider unavailable".to_owned());
        assert_eq!(
            page_body(&empty),
            format!("0 {}", t("users.sessions"))
        );
    }
}
