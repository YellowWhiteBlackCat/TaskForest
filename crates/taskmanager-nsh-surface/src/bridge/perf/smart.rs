//! Read-only SMART facts for the selected, generation-bound disk.

use taskforest_core::core::device_state::DeviceStatus;
use taskforest_core::core::identity::{DeviceGeneration, DeviceId};
use taskforest_core::core::metrics::{DiskMetrics, SmartAvailability, SystemSnapshot};
use taskforest_core::core::smart::SmartSelfTestKind;
use taskmanager_application::system_timeline::SystemPageSection;
use taskforest_core::core::storage_health::is_nvme_wear_critical;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::smart::{
    endurance_used_readout, self_test_intent, smart_section_visible, smart_temperature_label,
    spare_pool_readout,
};
use taskmanager_shell::presentation::{
    device_status_i18n_key, effective_smart_status, smart_availability_i18n_key, temperature_c,
};

use super::super::{LocalBar, Session};
use crate::text::one_line;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SmartLease {
    disk: DeviceId,
    generation: DeviceGeneration,
}

impl SmartLease {
    pub(in crate::bridge) fn admit(disk: &DiskMetrics) -> Option<Self> {
        (!disk.device_id.is_empty()
            && disk.device_generation.is_valid()
            && smart_section_visible(disk))
        .then(|| Self {
            disk: DeviceId::new(disk.device_id.clone()),
            generation: disk.device_generation,
        })
    }

    fn matches(&self, disk: &DiskMetrics) -> bool {
        self.disk.as_str() == disk.device_id && self.generation == disk.device_generation
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmartAction {
    Open(SmartLease),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SmartFactKind {
    Disk,
    Source,
    Temperature,
    CriticalTemperature,
    Sensor(usize),
    Endurance,
    Spare,
    PowerOn,
    UnsafeShutdowns,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartFact {
    pub kind: SmartFactKind,
    pub label: String,
    pub value: String,
    pub tone: SmartTone,
}

impl SmartFact {
    fn normal(kind: SmartFactKind, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            kind,
            label: label.into(),
            value: value.into(),
            tone: SmartTone::Normal,
        }
    }

    #[must_use]
    fn highlighted(mut self, warning: bool) -> Self {
        if warning {
            self.tone = SmartTone::Warning;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmartTone {
    #[default]
    Normal,
    Quiet,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmartEvidence {
    Readout {
        facts: Vec<SmartFact>,
        alert: Option<&'static str>,
    },
    TargetUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartDetails {
    pub disk: String,
    pub evidence: SmartEvidence,
}

#[derive(Debug)]
pub(in crate::bridge) struct SmartInspectTarget {
    lease: SmartLease,
    original_name: String,
}

fn disk_name(disk: &DiskMetrics) -> String {
    let clean = one_line(disk.name.trim_start_matches("/dev/"));
    if clean.is_empty() {
        one_line(&disk.device_id).into_owned()
    } else {
        clean.into_owned()
    }
}

fn source_fact(disk: &DiskMetrics) -> SmartFact {
    let status = effective_smart_status(disk);
    let state = match status {
        DeviceStatus::PermissionDenied | DeviceStatus::Stale => device_status_i18n_key(status),
        DeviceStatus::MissingTool => smart_availability_i18n_key(SmartAvailability::MissingTool),
        DeviceStatus::Healthy | DeviceStatus::Unsupported => {
            smart_availability_i18n_key(disk.smart_availability)
        }
    };
    SmartFact::normal(SmartFactKind::Source, t("disk.smart_status"), t(state)).highlighted(
        matches!(
            status,
            DeviceStatus::PermissionDenied | DeviceStatus::MissingTool | DeviceStatus::Stale
        ),
    )
}

fn thermal_facts(disk: &DiskMetrics) -> impl Iterator<Item = SmartFact> + '_ {
    let critical = disk.smart_critical_warning == Some(true);
    let primary = disk.smart_temperature_c.filter(|temp| temp.is_finite());
    [
        primary.map(|temp| {
            SmartFact::normal(
                SmartFactKind::Temperature,
                smart_temperature_label(t("common.temperature"), critical),
                temperature_c(temp),
            )
            .highlighted(critical)
        }),
        disk.smart_temp_critical_c
            .filter(|temp| temp.is_finite() && (*temp > 0.0 || primary.is_none()))
            .map(|temp| {
                SmartFact::normal(
                    SmartFactKind::CriticalTemperature,
                    t("disk.critical_temp"),
                    temperature_c(temp),
                )
            }),
    ]
    .into_iter()
    .flatten()
    .chain(
        disk.smart_temperature_sensors_c
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, temp)| temp.is_finite())
            .map(|(at, temp)| {
                SmartFact::normal(
                    SmartFactKind::Sensor(at),
                    format!("{} {}", t("disk.temperature_sensor"), at + 1),
                    temperature_c(temp),
                )
            }),
    )
}

fn optional_facts(disk: &DiskMetrics) -> impl Iterator<Item = SmartFact> {
    [
        disk.smart_percent_used
            .filter(|n| n.is_finite())
            .map(|percent| {
                SmartFact::normal(
                    SmartFactKind::Endurance,
                    t("disk.endurance_used"),
                    endurance_used_readout(Some(percent), Some(t("disk.exceeded_rated_life"))),
                )
                .highlighted(is_nvme_wear_critical(percent))
            }),
        disk.smart_available_spare_pct
            .filter(|n| n.is_finite())
            .map(|_| {
                SmartFact::normal(
                    SmartFactKind::Spare,
                    t("disk.available_spare"),
                    spare_pool_readout(disk, Some(t("disk.spare_warning_clause"))),
                )
                .highlighted(disk.smart_spare_pool_needs_warning())
            }),
        disk.smart_power_on_hours.map(|hours| {
            let days = hours / 24;
            SmartFact::normal(
                SmartFactKind::PowerOn,
                t("disk.power_on_hours"),
                format!("{hours} h  ({:.1} yr, {days} d)", days as f64 / 365.25),
            )
        }),
        disk.smart_unsafe_shutdowns.map(|count| {
            SmartFact::normal(
                SmartFactKind::UnsafeShutdowns,
                t("disk.unsafe_shutdowns"),
                count.to_string(),
            )
        }),
    ]
    .into_iter()
    .flatten()
}

impl SmartDetails {
    fn project(disk: &DiskMetrics) -> Self {
        let name = disk_name(disk);
        let facts = [
            SmartFact::normal(SmartFactKind::Disk, t("common.disk"), name.clone()),
            source_fact(disk),
        ]
        .into_iter()
        .chain(thermal_facts(disk))
        .chain(optional_facts(disk))
        .collect();
        Self {
            disk: name,
            evidence: SmartEvidence::Readout {
                facts,
                alert: (disk.smart_critical_warning == Some(true)).then(|| t("disk.warning_text")),
            },
        }
    }
}

impl Session {
    pub(in crate::bridge) fn selected_storage_disk(&self) -> Option<&DiskMetrics> {
        let id = self.selected_device.as_deref()?.strip_prefix("disk:")?;
        self.shell
            .projection()
            .snapshot
            .as_ref()?
            .disks
            .iter()
            .find(|disk| disk.device_id == id)
    }

    /// Arm the shared SMART-test confirmation from System > Health.
    /// The lease is checked against the current device generation before the
    /// owner creates any pending provider effect.
    pub(in crate::bridge) fn arm_system_smart_test(
        &mut self,
        lease: SmartLease,
        kind: SmartSelfTestKind,
    ) {
        if self.shell.page() != AppPage::System
            || self.system_section != SystemPageSection::Health
            || !self.base_page_owns_input()
        {
            return;
        }
        let Some(disk) = self
            .shell
            .projection()
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.disks.iter().find(|disk| lease.matches(disk)))
        else {
            return;
        };
        let Some(intent) = self_test_intent(disk, kind) else {
            return;
        };
        let _ = self.shell.arm_smart_self_test(intent);
    }

    /// The command carried by an existing Performance control. Recheck
    /// its captured generation before giving the read-only panel input.
    pub fn smart_action(&mut self, action: SmartAction) {
        match action {
            SmartAction::Close => {
                if !self.confirmation_active() {
                    self.close_smart_details();
                }
            }
            SmartAction::Open(lease) => {
                if self.shell.page() != AppPage::Performance
                    || self.replay_is_presented()
                    || self.local_bar != LocalBar::None
                    || self.shell.interaction_surface().is_some()
                {
                    return;
                }
                let Some(disk) = self
                    .selected_storage_disk()
                    .filter(|disk| lease.matches(disk) && smart_section_visible(disk))
                else {
                    return;
                };
                let original_name = disk_name(disk);
                if self.show_bar(LocalBar::SmartDetails) {
                    self.smart_inspect = Some(SmartInspectTarget {
                        lease,
                        original_name,
                    });
                }
            }
        }
    }

    pub fn close_smart_details(&mut self) {
        if self.local_bar == LocalBar::SmartDetails {
            self.smart_inspect = None;
            self.close_bar(LocalBar::SmartDetails);
        }
    }

    pub(in crate::bridge) fn smart_details(
        &self,
        snapshot: Option<&SystemSnapshot>,
    ) -> Option<SmartDetails> {
        let target = self.smart_inspect.as_ref()?;
        let disk =
            snapshot.and_then(|frame| frame.disks.iter().find(|disk| target.lease.matches(disk)));
        Some(disk.map_or_else(
            || SmartDetails {
                disk: target.original_name.clone(),
                evidence: SmartEvidence::TargetUnavailable,
            },
            SmartDetails::project,
        ))
    }
}

#[cfg(test)]
#[path = "../../../tests/headless/bridge_disk_smart_tests.rs"]
mod tests;
