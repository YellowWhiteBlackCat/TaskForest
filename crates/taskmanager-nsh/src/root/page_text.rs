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
        // Rows belong to the keyed, selectable viewport. Never prepend a
        // second (unbounded, non-interactive) copy above the scroll owner.
        PageKind::Services => list_summary(
            model,
            &model.services,
            "svc.total",
            "empty.no_services_reported",
        ),
        PageKind::Startup => list_summary(
            model,
            &model.startup,
            "tab.startup",
            "empty.no_startup_reported",
        ),
        PageKind::Users => list_summary(
            model,
            &model.sessions,
            "users.sessions_title",
            "empty.unavailable_title",
        ),
        PageKind::AppHistory => model.history_status.clone().unwrap_or_default(),
    }
}

fn list_summary(
    model: &ViewModel,
    rows: &[ListRow],
    label: &'static str,
    empty: &'static str,
) -> String {
    if !rows.is_empty() {
        return format!("{}: {}", t(label), model.list_page.total);
    }
    if !model.search_query.is_empty()
        && matches!(model.page, PageKind::Services | PageKind::Startup)
    {
        return t("empty.no_match")
            .replace("{noun}", t(label))
            .replace("{query}", &model.search_query);
    }
    if model.page == PageKind::Services && model.service_filter != "all" {
        return t("empty.no_services_match_query").to_owned();
    }
    if model.page == PageKind::Startup && model.startup_filter != "all" {
        return format!("{}: 0", t(label));
    }
    t(empty).to_owned()
}

pub(super) fn note_text(model: &ViewModel) -> String {
    match model.status {
        SessionStatus::Demo => t("demo.no_host_actions").to_owned(),
        SessionStatus::Waiting => model.warmup_hint().to_owned(),
        SessionStatus::Failed => model.error.clone().unwrap_or_default(),
        SessionStatus::Ready => String::new(),
    }
}

pub(super) fn page_list(model: &ViewModel) -> Vec<(usize, ListRow)> {
    let rows: &[ListRow] = match model.page {
        PageKind::Services => &model.services,
        PageKind::Startup => &model.startup,
        PageKind::Users => &model.sessions,
        PageKind::AppHistory => &model.history_rows,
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
