//! One cgroup-v2 resource-limits editor bound to the observed process
//! snapshot. Drafts carry the exact frozen target and insights revision that
//! produced them, so a refresh or PID reuse can never redirect a painted edit.

use taskforest_contract::CapabilityId;
use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::process::ProcessLiveKey;
use taskforest_core::core::process_telemetry::{
    LimitValue, ProcessResourceSnapshot, ResourceGroupCpuLimit, ResourceGroupLimitRequest,
};
use taskmanager_application::i18n::{control_error_detail, t};
use taskmanager_application::{
    PlatformEffect, ProcessInsightFacetState, ProcessInsightUnavailable, ProcessInsightsRevision,
    ProjectedProcessInsights, project_process_resources,
};
use taskmanager_shell::presentation::{bytes, missing_value};

use super::{LocalBar, Session};
use crate::text::one_line;

const DRAFT_MAX: usize = 64;
const DEFAULT_CPU_PERIOD_MICROS: u64 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceLimitsStamp {
    target: ProcessLiveKey,
    revision: ProcessInsightsRevision,
}

impl ResourceLimitsStamp {
    fn of(projection: &ProjectedProcessInsights) -> Option<Self> {
        Some(Self {
            target: projection.target.live_key()?,
            revision: projection.revision,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceLimitField {
    MemoryMax,
    MemoryHigh,
    CpuMax,
    PidsMax,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceLimitsDrafts {
    pub memory_max: String,
    pub memory_high: String,
    pub cpu_max: String,
    pub pids_max: String,
}

impl ResourceLimitsDrafts {
    #[must_use]
    pub fn field(&self, field: ResourceLimitField) -> &str {
        match field {
            ResourceLimitField::MemoryMax => &self.memory_max,
            ResourceLimitField::MemoryHigh => &self.memory_high,
            ResourceLimitField::CpuMax => &self.cpu_max,
            ResourceLimitField::PidsMax => &self.pids_max,
        }
    }

    fn set(&mut self, field: ResourceLimitField, text: String) {
        match field {
            ResourceLimitField::MemoryMax => self.memory_max = text,
            ResourceLimitField::MemoryHigh => self.memory_high = text,
            ResourceLimitField::CpuMax => self.cpu_max = text,
            ResourceLimitField::PidsMax => self.pids_max = text,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceLimitsAction {
    Edit(ResourceLimitsStamp, ResourceLimitField, String),
    Apply(ResourceLimitsStamp),
    Retry,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLimitsView {
    pub status: String,
    pub ready: Option<ResourceLimitsStamp>,
    pub retry: bool,
    pub apply: bool,
    pub drafts: ResourceLimitsDrafts,
    pub draft_notice: Option<&'static str>,
}

impl ResourceLimitsView {
    fn waiting(status: String, retry: bool) -> Self {
        Self {
            status,
            ready: None,
            retry,
            apply: false,
            drafts: ResourceLimitsDrafts::default(),
            draft_notice: None,
        }
    }
}

fn unlimited_text() -> String {
    t("proc_insights.unlimited").to_owned()
}

fn format_bytes_limit(limit: LimitValue) -> String {
    match limit {
        LimitValue::Unlimited => unlimited_text(),
        LimitValue::Value(value) => bytes(value),
    }
}

fn format_cpu_limit(quota: Option<LimitValue>, period: Option<u64>) -> String {
    match (quota, period) {
        (Some(LimitValue::Value(quota)), Some(period)) if period > 0 => {
            precise_percent_text(quota as f64 / period as f64 * 100.0)
        }
        (Some(LimitValue::Unlimited), _) => unlimited_text(),
        (Some(LimitValue::Value(quota)), _) => format!("{quota}µs"),
        (None, _) => String::new(),
    }
}

fn baseline_drafts(snapshot: &ProcessResourceSnapshot) -> ResourceLimitsDrafts {
    let quota = snapshot.current_cpu_time_quota_micros();
    let period = snapshot.current_cpu_time_period_micros();
    ResourceLimitsDrafts {
        memory_max: snapshot
            .current_memory_limit()
            .map_or_else(String::new, format_bytes_limit),
        memory_high: snapshot
            .current_memory_high_limit()
            .map_or_else(String::new, format_bytes_limit),
        cpu_max: format_cpu_limit(quota, period),
        pids_max: snapshot
            .current_process_limit()
            .map_or_else(String::new, |limit| match limit {
                LimitValue::Unlimited => unlimited_text(),
                LimitValue::Value(value) => value.to_string(),
            }),
    }
}

fn cpu_period(snapshot: &ProcessResourceSnapshot) -> u64 {
    snapshot
        .current_cpu_time_period_micros()
        .filter(|period| *period > 0)
        .unwrap_or(DEFAULT_CPU_PERIOD_MICROS)
}

fn parse_memory_limit(text: &str) -> Option<LimitValue> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("max") || text.eq_ignore_ascii_case("unlimited") {
        return Some(LimitValue::Unlimited);
    }
    let split = text
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '_'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number = number.replace('_', "").parse::<f64>().ok()?;
    if !number.is_finite() || number <= 0.0 {
        return None;
    }
    let multiplier = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1.0_f64,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let bytes = number * multiplier;
    let rounded = bytes.round();
    if !bytes.is_finite()
        || (bytes - rounded).abs() > 0.000_001
        || rounded < 1.0
        || rounded > u64::MAX as f64
    {
        return None;
    }
    Some(LimitValue::Value(rounded as u64))
}

fn parse_pids_limit(text: &str) -> Option<LimitValue> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("max") || text.eq_ignore_ascii_case("unlimited") {
        return Some(LimitValue::Unlimited);
    }
    text.parse::<u64>()
        .ok()
        .filter(|value| *value > 0)
        .map(LimitValue::Value)
}

fn parse_cpu_limit(text: &str, period: u64) -> Option<LimitValue> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("max") || text.eq_ignore_ascii_case("unlimited") {
        return Some(LimitValue::Unlimited);
    }
    let percent = text.strip_suffix('%')?.trim().parse::<f64>().ok()?;
    if !percent.is_finite() || percent <= 0.0 {
        return None;
    }
    let quota = percent / 100.0 * period as f64;
    let rounded = quota.round();
    if !quota.is_finite()
        || (quota - rounded).abs() > 0.000_001
        || rounded < 1.0
        || rounded > u64::MAX as f64
    {
        return None;
    }
    Some(LimitValue::Value(rounded as u64))
}

fn parse_changes(
    drafts: &ResourceLimitsDrafts,
    baseline: &ResourceLimitsDrafts,
    period: u64,
) -> Result<Option<ResourceGroupLimitRequest>, ()> {
    let changed = |field: ResourceLimitField| {
        let draft = drafts.field(field).trim();
        !draft.is_empty() && draft != baseline.field(field).trim()
    };
    let mut request = ResourceGroupLimitRequest::default();
    let mut any = false;
    if changed(ResourceLimitField::MemoryMax) {
        request.memory = Some(parse_memory_limit(drafts.memory_max.as_str()).ok_or(())?);
        any = true;
    }
    if changed(ResourceLimitField::MemoryHigh) {
        request.memory_high = Some(parse_memory_limit(drafts.memory_high.as_str()).ok_or(())?);
        any = true;
    }
    if changed(ResourceLimitField::CpuMax) {
        let quota = parse_cpu_limit(drafts.cpu_max.as_str(), period).ok_or(())?;
        request.cpu = Some(ResourceGroupCpuLimit {
            quota,
            period_micros: period,
        });
        any = true;
    }
    if changed(ResourceLimitField::PidsMax) {
        request.processes = Some(parse_pids_limit(drafts.pids_max.as_str()).ok_or(())?);
        any = true;
    }
    Ok(any.then_some(request))
}

fn unavailable_detail(reason: ProcessInsightUnavailable) -> String {
    match reason {
        ProcessInsightUnavailable::Provider(failure) => control_error_detail(failure).to_owned(),
        ProcessInsightUnavailable::Submission(kind) => match kind {
            taskforest_contract::SubmissionErrorKind::UnsupportedCapability => {
                t("proc_insights.unsupported").to_owned()
            }
            taskforest_contract::SubmissionErrorKind::RuntimeStopped => {
                t("proc_insights.worker_disconnected").to_owned()
            }
            taskforest_contract::SubmissionErrorKind::Busy
            | taskforest_contract::SubmissionErrorKind::InvalidRequest => {
                t("proc_insights.provider_unavailable").to_owned()
            }
        },
    }
}

impl Session {
    fn resource_limits_projection(&self) -> Option<&ProjectedProcessInsights> {
        let focused = self.focused_process()?;
        let key = ProcessLiveKey::from_process(focused)?;
        self.shell
            .projection()
            .process_insights
            .as_ref()
            .filter(|projection| projection.target.live_key() == Some(key))
    }

    pub(super) fn resource_limits_view(&self) -> Option<ResourceLimitsView> {
        if self.local_bar != LocalBar::ResourceLimits {
            return None;
        }
        if self.focused_process().is_none() {
            return Some(ResourceLimitsView::waiting(
                t("feedback.target_changed").to_owned(),
                false,
            ));
        }
        let Some(projection) = self.resource_limits_projection() else {
            return Some(ResourceLimitsView::waiting(
                t("common.collecting_telemetry").to_owned(),
                false,
            ));
        };
        let snapshot = match &projection.resources {
            ProcessInsightFacetState::Pending => {
                return Some(ResourceLimitsView::waiting(
                    t("common.collecting_telemetry").to_owned(),
                    false,
                ));
            }
            ProcessInsightFacetState::Unavailable(reason) => {
                return Some(ResourceLimitsView::waiting(
                    unavailable_detail(*reason),
                    true,
                ));
            }
            ProcessInsightFacetState::Current(snapshot) => snapshot,
        };
        let Some(stamp) = ResourceLimitsStamp::of(projection) else {
            return Some(ResourceLimitsView::waiting(
                t("feedback.target_changed").to_owned(),
                false,
            ));
        };
        let baseline = baseline_drafts(snapshot);
        let drafts = self
            .resource_limits_drafts
            .as_ref()
            .filter(|(edited, _)| *edited == stamp)
            .map_or_else(|| baseline.clone(), |(_, drafts)| drafts.clone());
        let period = cpu_period(snapshot);
        let parsed = parse_changes(&drafts, &baseline, period);
        let writeable = self
            .optional_process_capability(&CapabilityId::PROCESS_RESOURCE_CONTROL)
            .allows_request();
        let dirty = drafts != baseline;
        let draft_notice = if !writeable {
            Some(t("feedback.unsupported"))
        } else {
            match &parsed {
                Err(()) => Some(t("proc.resource_limits_invalid")),
                Ok(None) if dirty => Some(t("proc.resource_limits_unchanged")),
                _ => None,
            }
        };
        let group = project_process_resources(snapshot)
            .resource_group
            .map_or_else(missing_value, |group| one_line(group).into_owned());
        let status = format!(
            "{}\n{}: {}",
            one_line(&projection.target.name),
            t("proc_insights.resource_group"),
            group
        );
        Some(ResourceLimitsView {
            status,
            ready: Some(stamp),
            retry: false,
            apply: writeable && matches!(parsed, Ok(Some(_))),
            drafts,
            draft_notice,
        })
    }

    fn matches_resource_limits(&self, expected: ResourceLimitsStamp) -> bool {
        if self.local_bar != LocalBar::ResourceLimits || self.shell.pending_confirmation().is_some()
        {
            return false;
        }
        self.resource_limits_view().and_then(|view| view.ready) == Some(expected)
    }

    pub fn open_resource_limits(&mut self) {
        if !self.show_bar(LocalBar::ResourceLimits) {
            return;
        }
        self.resource_limits_drafts = None;
        let Some(target) = self.shell.selected_process_identity() else {
            return;
        };
        if self.demo && self.platform.is_none() {
            super::properties::seed_demo_process_insights(&mut self.shell, target);
            return;
        }
        let effect = self.shell.request_process_insights();
        self.queue(effect);
    }

    pub fn close_resource_limits(&mut self) {
        self.resource_limits_drafts = None;
        self.close_bar(LocalBar::ResourceLimits);
    }

    /// Edits carry the stamp of the observed snapshot that painted them.
    pub fn resource_limits_action(&mut self, action: ResourceLimitsAction) {
        match action {
            ResourceLimitsAction::Edit(expected, field, text)
                if self.matches_resource_limits(expected) =>
            {
                self.set_resource_limits_draft(field, &text);
            }
            ResourceLimitsAction::Apply(expected) if self.matches_resource_limits(expected) => {
                let effect = self.resource_limits_effect();
                self.queue(effect);
            }
            ResourceLimitsAction::Retry
                if self.resource_limits_view().is_some_and(|view| view.retry) =>
            {
                self.resource_limits_drafts = None;
                if self.demo && self.platform.is_none() {
                    if let Some(target) = self.shell.selected_process_identity() {
                        super::properties::seed_demo_process_insights(&mut self.shell, target);
                    }
                } else {
                    let effect = self.shell.request_process_insights();
                    self.queue(effect);
                }
            }
            ResourceLimitsAction::Close if self.local_bar == LocalBar::ResourceLimits => {
                self.close_resource_limits();
            }
            _ => {}
        }
    }

    fn set_resource_limits_draft(&mut self, field: ResourceLimitField, text: &str) {
        let Some(view) = self.resource_limits_view() else {
            return;
        };
        let Some(stamp) = view.ready else {
            return;
        };
        let draft = if text.len() <= DRAFT_MAX {
            text.to_owned()
        } else {
            "…".to_owned()
        };
        let mut drafts = view.drafts;
        drafts.set(field, draft);
        self.resource_limits_drafts = Some((stamp, drafts));
    }

    pub(super) fn resource_limits_effect(&mut self) -> Option<PlatformEffect> {
        if self.local_bar != LocalBar::ResourceLimits
            || self.shell.pending_confirmation().is_some()
            || !self
                .optional_process_capability(&CapabilityId::PROCESS_RESOURCE_CONTROL)
                .allows_request()
        {
            return None;
        }
        let (target, request) = {
            let projection = self.resource_limits_projection()?;
            let snapshot = match &projection.resources {
                ProcessInsightFacetState::Current(snapshot) => snapshot,
                _ => return None,
            };
            let stamp = ResourceLimitsStamp::of(projection)?;
            let baseline = baseline_drafts(snapshot);
            let drafts = self
                .resource_limits_drafts
                .as_ref()
                .filter(|(edited, _)| *edited == stamp)
                .map_or_else(|| baseline.clone(), |(_, drafts)| drafts.clone());
            let request = parse_changes(&drafts, &baseline, cpu_period(snapshot)).ok()??;
            (projection.target.clone(), request)
        };
        self.shell
            .request_process_resource_limits_for(target, request)
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_resource_limits_editor_tests.rs"]
mod tests;
