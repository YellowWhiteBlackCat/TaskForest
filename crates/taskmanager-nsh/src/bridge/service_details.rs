//! Selected-service details text, including the correlated dependency
//! projection, for the ServiceDetails bar.

use taskforest_core::core::services::ServiceRelationKind;
use taskmanager_application::i18n::t;
use taskmanager_shell::ShellApp;

/// Selected-service details text for the ServiceDetails bar.
pub(super) fn service_details_text(shell: &ShellApp, cursor: usize) -> String {
    shell
        .visible_service_at(cursor)
        .map(|service| {
            let mut out = format!(
                "{}\n{}: {}\n{}: {:?}\n{}: {}\n{}: {}\n{}: {}\n{}",
                t("dialog.service_details"),
                t("common.name"),
                service.name,
                t("common.status"),
                service.status,
                t("svc.load_state"),
                service.load_state,
                t("svc.active_state"),
                service.active_state,
                t("svc.sub_state"),
                service.sub_state,
                service.description,
            );
            let dependencies = &shell.service_dependencies;
            if dependencies.target() == Some(&service.id) {
                if let Some(projected) = dependencies.projected() {
                    for (key, kind) in [
                        ("svc.requires", ServiceRelationKind::Requires),
                        ("svc.wants", ServiceRelationKind::Wants),
                        ("svc.wanted_by", ServiceRelationKind::WantedBy),
                        ("svc.after", ServiceRelationKind::After),
                    ] {
                        let targets = projected
                            .relation_targets(&kind)
                            .map(|target| target.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        let value = if targets.is_empty() {
                            "—".to_owned()
                        } else {
                            targets
                        };
                        out.push_str(&format!("\n{}: {value}", t(key)));
                    }
                }
                if dependencies.is_loading() {
                    out.push_str(&format!("\n{}", t("svc.details_loading")));
                }
                if let Some(failure) = dependencies.failure() {
                    out.push_str(&format!("\n{}: {failure:?}", t("svc.failure_cause")));
                }
            }
            out
        })
        .unwrap_or_default()
}
