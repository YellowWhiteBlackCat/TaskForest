//! Pending-confirmation copy projected for the root dialog bar.
//!
//! Copy keys mirror the GPUI confirmation renderers exactly; the owner
//! locale dictionary stays the single authority.

use taskforest_core::core::process::{FrozenProcessIdentity, ProcessBatchIntent};
use taskforest_core::core::services::{ServiceAction, ServiceItem};
use taskforest_core::core::smart::SmartSelfTestKind;
use taskmanager_application::PendingConfirmation;
use taskmanager_application::i18n::{session_control_action_label, t};
use taskmanager_shell::presentation::process_batch_action_label;

use crate::text::one_line;

/// Show the exact members captured by the gate, not a second walk of
/// the current process list. A tree is root-first in the preview even
/// though its execution set is leaf-first.
fn batch_preview(intent: &ProcessBatchIntent) -> String {
    const PREVIEW_ROWS: usize = 6;
    let mut message = t("proc.batch_confirm_message")
        .replace("{action}", &process_batch_action_label(intent.action))
        .replace("{count}", &intent.targets.len().to_string());
    let mut append = |target: &FrozenProcessIdentity, depth: u32| {
        message.push('\n');
        for _ in 0..depth.min(6) {
            message.push_str("  ");
        }
        message.push_str(t("proc.pid"));
        message.push(' ');
        message.push_str(&target.pid.to_string());
        message.push_str(" · ");
        let name = one_line(&target.name);
        let mut name = name.chars();
        message.extend(name.by_ref().take(48));
        if name.next().is_some() {
            message.push('…');
        }
    };
    let tree = intent.collateral_rows();
    if tree.is_empty() {
        for target in intent.targets.iter().take(PREVIEW_ROWS) {
            append(target, 0);
        }
    } else {
        for member in tree.iter().take(PREVIEW_ROWS) {
            append(member.identity(), member.depth());
        }
    }
    if let Some(remaining) = intent.targets.len().checked_sub(PREVIEW_ROWS)
        && remaining > 0
    {
        message.push('\n');
        message.push_str(&t("common.more_rows").replace("{count}", &remaining.to_string()));
    }
    message
}

/// Project one pending confirmation into root dialog copy, mirroring the
/// GPUI renderers' keys and placeholder substitution.
pub(super) fn overlay_info(pending: &PendingConfirmation, services: &[ServiceItem]) -> OverlayInfo {
    match pending {
        PendingConfirmation::EndTask(target) => OverlayInfo {
            title: t("proc.confirm_end_title").to_owned(),
            body: t("proc.confirm_end_message")
                .replace("{pid}", &target.pid.to_string())
                .replace("{count}", "0")
                .replace("{name}", &one_line(&target.name)),
            confirm_label: t("proc.end_task").to_owned(),
        },
        PendingConfirmation::ProcessBatch(intent) => OverlayInfo {
            title: t("proc.batch_confirm_title")
                .replace("{count}", &intent.targets.len().to_string()),
            body: batch_preview(intent),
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
                body: t(body_key).replace("{name}", &one_line(&display_name)),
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
            .replace("{name}", &one_line(&request.entry.name)),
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
                .replace("{id}", &one_line(intent.session.id.as_str()))
                .replace("{user}", &one_line(&intent.session.user));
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
                .replace("{disk}", &one_line(&intent.display_name)),
            confirm_label: t("health.confirm").to_owned(),
        },
        PendingConfirmation::SocketDisconnect(pending) => {
            let target = &pending.command.target;
            OverlayInfo {
                title: t("port_browser.confirm_title").to_owned(),
                body: t("port_browser.confirm_message")
                    .replace("{pid}", &target.process.pid().to_string())
                    .replace("{local}", &target.connection.local.to_string())
                    .replace("{remote}", &target.connection.remote.to_string())
                    .replace("{state}", pending.command.observed_state.as_str()),
                confirm_label: t("port_browser.disconnect").to_owned(),
            }
        }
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
