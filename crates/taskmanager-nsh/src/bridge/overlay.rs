//! Pending-confirmation copy projected for the root dialog bar.
//!
//! Copy keys mirror the GPUI confirmation renderers exactly; the owner
//! locale dictionary stays the single authority.

use taskforest_core::core::services::{ServiceAction, ServiceItem};
use taskforest_core::core::smart::SmartSelfTestKind;
use taskmanager_application::PendingConfirmation;
use taskmanager_application::i18n::{session_control_action_label, t};
use taskmanager_shell::presentation::process_batch_action_label;

/// Project one pending confirmation into root dialog copy, mirroring the
/// GPUI renderers' keys and placeholder substitution.
pub(super) fn overlay_info(pending: &PendingConfirmation, services: &[ServiceItem]) -> OverlayInfo {
    match pending {
        PendingConfirmation::EndTask(target) => OverlayInfo {
            title: t("proc.confirm_end_title").to_owned(),
            body: t("proc.confirm_end_message")
                .replace("{name}", &target.name)
                .replace("{pid}", &target.pid.to_string())
                .replace("{count}", "0"),
            confirm_label: t("proc.end_task").to_owned(),
        },
        PendingConfirmation::ProcessBatch(intent) => OverlayInfo {
            title: t("proc.batch_confirm_title")
                .replace("{count}", &intent.targets.len().to_string()),
            body: t("proc.batch_confirm_message")
                .replace("{action}", &process_batch_action_label(intent.action))
                .replace("{count}", &intent.targets.len().to_string()),
            confirm_label: process_batch_action_label(intent.action),
        },
        PendingConfirmation::ServiceControl(target) => {
            let display_name = services
                .iter()
                .find(|service| service.id == target.service_id)
                .map(|service| service.name.clone())
                .unwrap_or_else(|| target.service_id.as_str().to_owned());
            let (title_key, body_key, confirm_key) = match target.action {
                ServiceAction::Stop => (
                    "svc.confirm_stop_title",
                    "svc.confirm_stop_message",
                    "svc.stop",
                ),
                ServiceAction::Restart => (
                    "svc.confirm_restart_title",
                    "svc.confirm_restart_message",
                    "svc.restart",
                ),
                ServiceAction::Disable => (
                    "svc.confirm_disable_title",
                    "svc.confirm_disable_message",
                    "common.disable",
                ),
                ServiceAction::Start => (
                    "svc.confirm_start_title",
                    "svc.confirm_start_message",
                    "svc.start",
                ),
                ServiceAction::Enable => (
                    "svc.confirm_enable_title",
                    "svc.confirm_enable_message",
                    "svc.enable",
                ),
                ServiceAction::ReloadDaemon => (
                    "svc.confirm_stop_title",
                    "svc.reload_daemon_message",
                    "svc.reload_daemon",
                ),
            };
            OverlayInfo {
                title: t(title_key).to_owned(),
                body: t(body_key).replace("{name}", &display_name),
                confirm_label: t(confirm_key).to_owned(),
            }
        }
        PendingConfirmation::StartupControl(request) => OverlayInfo {
            title: t("startup.confirm_toggle_title").to_owned(),
            body: t(if request.enabled {
                "startup.confirm_enable_message"
            } else {
                "startup.confirm_disable_message"
            })
            .replace("{name}", &request.entry.name),
            confirm_label: t(if request.enabled {
                "common.enable"
            } else {
                "common.disable"
            })
            .to_owned(),
        },
        PendingConfirmation::SessionControl(intent) => {
            let action = session_control_action_label(intent.action);
            let headline = t("confirm.session_headline")
                .replace("{action}", action)
                .replace("{id}", intent.session.id.as_str())
                .replace("{user}", &intent.session.user);
            OverlayInfo {
                title: t("confirm.session_title").to_owned(),
                body: format!("{headline}\n{}", t("confirm.provider_body")),
                confirm_label: action.to_owned(),
            }
        }
        PendingConfirmation::SmartSelfTest(intent) => OverlayInfo {
            title: t("health.confirm_title").to_owned(),
            body: t("health.confirm_body")
                .replace(
                    "{kind}",
                    t(match intent.kind {
                        SmartSelfTestKind::Short => "health.kind_short",
                        SmartSelfTestKind::Extended => "health.kind_extended",
                        SmartSelfTestKind::Conveyance => "health.kind_conveyance",
                    }),
                )
                .replace("{disk}", &intent.display_name),
            confirm_label: t("health.confirm").to_owned(),
        },
    }
}

/// The shared confirmation overlay projected for the root dialog bar.
/// Copy keys mirror the GPUI confirmation renderers exactly; the owner
/// locale dictionary stays the single authority.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayInfo {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
}
