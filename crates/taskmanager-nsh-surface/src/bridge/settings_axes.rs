//! Stage-2 settings axes for the bridge: color mode, high contrast,
//! refresh cadence, window decorations, startup page, gray-zero
//! cells, notifications + quiet hours, graph categories/points, unit
//! ladders, and permission-center authorization. Every action writes
//! the owner config field GPUI uses (ADR-063) and folds runtime state
//! through the same shell seams GPUI's config sync applies.

use std::time::Duration;

use taskforest_core::core::alerts::{NotificationPolicy, QuietBound, apply_quiet_hour_bound};
use taskforest_core::core::config::{
    STARTUP_PAGE_PERFORMANCE, STARTUP_PAGE_PROCESSES, STARTUP_PAGE_REMEMBER,
    WINDOW_DECORATIONS_CUSTOM, WINDOW_DECORATIONS_NATIVE, WINDOW_DECORATIONS_SYSTEM,
};
use taskmanager_application::TelemetryInterval;
use taskmanager_theme::ModePreference;
use taskmanager_ui_contract::presentation::settings::{CAPACITY_CHOICES, REFRESH_CHOICES_MS};

use super::{GlobalAction, LocalBar, Session};
use crate::theme_binding::font_availability;
use taskforest_core::config::Config;
use taskmanager_application::AppPage;
use taskmanager_application::i18n::{Language, current_language, set_language};
use taskmanager_shell::ShellApp;
use taskmanager_shell::presentation::privilege_center::PrivilegeCenterInputs;
use taskmanager_theme::tokens::{RowDensity, UiSize};
use taskmanager_theme::{FontChoice, FontRole, Skin};

/// Settings surface state projected from the owner configuration
/// snapshot (language / skin / refresh cadence / history recording).
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsInfo {
    pub language: String,
    pub skin: String,
    pub refresh_ms: u64,
    pub history_persistence: bool,
    pub ui_font: String,
    pub mono_font: String,
    pub ui_size: String,
    pub density: String,
    pub motion: String,
    pub text_rendering: String,
    pub mode: String,
    pub high_contrast: bool,
    pub window_decorations: String,
    pub startup_page: String,
    pub gray_zero_values: bool,
    pub notify_enabled: bool,
    pub quiet_hours: Option<(u16, u16)>,
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_disks: bool,
    pub show_network: bool,
    pub show_gpus: bool,
    pub show_network_wired: bool,
    pub show_network_wireless: bool,
    pub show_network_vpn: bool,
    pub show_network_virtual: bool,
    pub show_network_other: bool,
    pub graph_data_points: u32,
    pub sliding_graphs: bool,
    pub network_dynamic_scaling: bool,
    pub mem_use_bytes: bool,
    pub mem_use_base2: bool,
    pub drive_use_bytes: bool,
    pub drive_use_base2: bool,
    pub network_use_bytes: bool,
    pub network_use_base2: bool,
    pub setup_available: bool,
    pub privileges: Vec<PrivilegeRowView>,
}

/// One permission-center row as the settings bar renders it: owner
/// label/state copy keys plus whether an Authorize action is offered.
#[derive(Clone, Debug, PartialEq)]
pub struct PrivilegeRowView {
    pub label_key: &'static str,
    pub state_key: &'static str,
    pub actionable: bool,
}

/// Settings surface projection from the shell + owner config snapshot.
pub(super) fn settings_info(
    shell: &ShellApp,
    config: &Config,
    setup_available: bool,
) -> SettingsInfo {
    SettingsInfo {
        language: current_language().code().to_owned(),
        skin: config.skin.clone(),
        refresh_ms: config.refresh_ms,
        history_persistence: config.history_persistence,
        ui_font: config.ui_font.clone(),
        mono_font: config.mono_font.clone(),
        ui_size: config.ui_size.clone(),
        density: config.density.clone(),
        motion: config.motion.clone(),
        text_rendering: config.text_rendering.clone(),
        mode: config.mode.clone(),
        high_contrast: config.hc,
        window_decorations: config.window_decorations.clone(),
        startup_page: config.startup_page.clone(),
        gray_zero_values: config.gray_zero_values,
        notify_enabled: shell.projection().alert_center.policy().enabled,
        quiet_hours: shell
            .projection()
            .alert_center
            .policy()
            .quiet_hours
            .map(|hours| (hours.start_minutes, hours.end_minutes)),
        show_cpu: config.show_cpu,
        show_memory: config.show_memory,
        show_disks: config.show_disks,
        show_network: config.show_network,
        show_gpus: config.show_gpus,
        show_network_wired: config.show_network_wired,
        show_network_wireless: config.show_network_wireless,
        show_network_vpn: config.show_network_vpn,
        show_network_virtual: config.show_network_virtual,
        show_network_other: config.show_network_other,
        graph_data_points: config.graph_data_points,
        sliding_graphs: config.sliding_graphs,
        network_dynamic_scaling: config.network_dynamic_scaling,
        mem_use_bytes: config.memory_use_bytes,
        mem_use_base2: config.memory_use_base2,
        drive_use_bytes: config.drive_use_bytes,
        drive_use_base2: config.drive_use_base2,
        network_use_bytes: config.network_use_bytes,
        network_use_base2: config.network_use_base2,
        setup_available,
        privileges: PrivilegeCenterInputs::from_shell(shell)
            .rows()
            .into_iter()
            .map(|row| PrivilegeRowView {
                label_key: row.label_key,
                state_key: row.state.label_key(),
                actionable: row.action.is_some(),
            })
            .collect(),
    }
}

/// A declared picker value. The same action is used by a point-host pill
/// and a cell-host choice. Exact values avoid cycling through future rungs
/// or silently overwriting an off-step preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsChoice {
    Language(Language),
    Startup(StartupPreference),
    Skin(Skin),
    Mode(ModePreference),
    Size(UiSize),
    Density(RowDensity),
    Font(FontRole, FontChoice),
    Refresh(u64),
    Capacity(usize),
}

/// Startup options are the existing owner config tokens, not a host route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupPreference {
    Remember,
    Performance,
    Applications,
}

impl StartupPreference {
    pub const ALL: [Self; 3] = [Self::Remember, Self::Performance, Self::Applications];

    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Remember => STARTUP_PAGE_REMEMBER,
            Self::Performance => STARTUP_PAGE_PERFORMANCE,
            Self::Applications => STARTUP_PAGE_PROCESSES,
        }
    }

    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Remember => "settings.startup_remember",
            Self::Performance => "settings.startup_performance",
            Self::Applications => "settings.startup_processes",
        }
    }
}

#[derive(Clone, Copy)]
pub enum SettingsAction {
    Choose(SettingsChoice),
    Adjust(fn(&mut Session)),
    Authorize(&'static str),
    OpenShortcuts,
}

impl SettingsAction {
    /// Settings-button events are valid only while Settings owns the
    /// session. A late press from a replaced panel cannot write a policy.
    pub fn apply(self, session: &mut Session) {
        if session.local_bar != LocalBar::Settings
            || session.confirmation_active()
            || session.failed.is_some()
        {
            return;
        }
        match self {
            Self::Choose(choice) => session.choose_setting(choice),
            Self::Adjust(action) => action(session),
            Self::Authorize(label) => session.authorize_named_privilege(label),
            Self::OpenShortcuts => session.global_action(GlobalAction::Help),
        }
    }
}

impl Session {
    fn choose_setting(&mut self, choice: SettingsChoice) {
        match choice {
            SettingsChoice::Language(value) => self.set_settings_language(value),
            SettingsChoice::Startup(value) => {
                self.mutate_config(|c| c.startup_page = value.token().to_owned())
            }
            SettingsChoice::Skin(value) => self.set_settings_skin(value),
            SettingsChoice::Mode(value) => self.set_settings_mode(value),
            SettingsChoice::Size(value) => self.set_settings_size(value),
            SettingsChoice::Density(value) => self.set_settings_density(value),
            SettingsChoice::Font(role, choice) => self.set_settings_font(role, choice),
            SettingsChoice::Refresh(value) if REFRESH_CHOICES_MS.contains(&value) => {
                self.set_settings_refresh(value)
            }
            SettingsChoice::Capacity(value) if CAPACITY_CHOICES.contains(&value) => {
                if let Ok(points) = u32::try_from(value) {
                    self.mutate_config(|c| c.graph_data_points = points);
                }
            }
            SettingsChoice::Refresh(_) | SettingsChoice::Capacity(_) => {}
        }
    }

    pub(super) fn set_settings_language(&mut self, value: Language) {
        set_language(value);
        self.mutate_config(|c| c.language = Some(value.code().to_owned()));
    }

    pub(super) fn set_settings_skin(&mut self, value: Skin) {
        self.mutate_config(|c| c.skin = value.config_token().to_owned());
    }

    fn set_settings_mode(&mut self, value: ModePreference) {
        self.mutate_config(|c| c.mode = value.config_token().to_owned());
    }

    pub(super) fn set_settings_size(&mut self, value: UiSize) {
        self.mutate_config(|c| c.ui_size = value.config_token().to_owned());
    }

    pub(super) fn set_settings_density(&mut self, value: RowDensity) {
        self.mutate_config(|c| c.density = value.config_token().to_owned());
    }

    pub(super) fn set_settings_font(&mut self, role: FontRole, value: FontChoice) {
        if let FontChoice::Custom(family) = value
            && !font_availability().custom_families().contains(&family)
        {
            return;
        }
        let token = value.config_token(role).to_owned();
        self.mutate_config(|c| match role {
            FontRole::Ui => c.ui_font = token,
            FontRole::Mono => c.mono_font = token,
        });
    }

    fn set_settings_refresh(&mut self, millis: u64) {
        self.shell
            .set_telemetry_interval(TelemetryInterval::clamped(Duration::from_millis(millis)));
        self.mutate_config(|config| config.refresh_ms = millis);
    }

    fn authorize_named_privilege(&mut self, label: &'static str) {
        let rows = PrivilegeCenterInputs::from_shell(&self.shell).rows();
        if let Some(action) = rows
            .iter()
            .find(|row| row.label_key == label)
            .and_then(|row| row.action.as_ref())
        {
            self.queue(Some(action.effect()));
        }
    }
}
impl Session {
    /// Advance the color-mode axis through the theme owner's picker
    /// order (Light → Dark → EyeForest → System).
    pub fn cycle_mode(&mut self) {
        let current = ModePreference::from_config_token(&self.config_snapshot.mode);
        let index = ModePreference::CHOICES
            .iter()
            .position(|choice| *choice == current)
            .unwrap_or(0);
        let next = ModePreference::CHOICES[(index + 1) % ModePreference::CHOICES.len()];
        self.set_settings_mode(next);
    }

    /// Flip the high-contrast accessibility axis.
    pub fn toggle_high_contrast(&mut self) {
        let next = !self.config_snapshot.hc;
        self.mutate_config(|config| config.hc = next);
    }

    /// Advance the collector refresh interval to the next rung.
    pub fn cycle_refresh(&mut self) {
        let current = self.config_snapshot.refresh_ms;
        let next = REFRESH_CHOICES_MS
            .iter()
            .copied()
            .find(|step| *step > current)
            .unwrap_or(REFRESH_CHOICES_MS[0]);
        self.set_settings_refresh(next);
    }

    /// Advance the window-decorations policy (persisted token; the
    /// GPUI host backend owns the live window frame negotiation).
    pub fn cycle_window_decorations(&mut self) {
        const LADDER: [&str; 3] = [
            WINDOW_DECORATIONS_SYSTEM,
            WINDOW_DECORATIONS_NATIVE,
            WINDOW_DECORATIONS_CUSTOM,
        ];
        let current = self.config_snapshot.window_decorations.clone();
        let index = LADDER
            .iter()
            .position(|token| *token == current)
            .unwrap_or(0);
        let next = LADDER[(index + 1) % LADDER.len()];
        self.mutate_config(|config| config.window_decorations = next.to_owned());
    }

    /// Advance the startup-page policy (remember → performance → apps).
    pub fn cycle_startup_page(&mut self) {
        const LADDER: [&str; 3] = [
            STARTUP_PAGE_REMEMBER,
            STARTUP_PAGE_PERFORMANCE,
            STARTUP_PAGE_PROCESSES,
        ];
        let current = self.config_snapshot.startup_page.clone();
        let index = LADDER
            .iter()
            .position(|token| *token == current)
            .unwrap_or(0);
        let next = LADDER[(index + 1) % LADDER.len()];
        self.mutate_config(|config| config.startup_page = next.to_owned());
    }

    /// Flip gray-zero cell dimming on the Apps page.
    pub fn toggle_gray_zero_values(&mut self) {
        let next = !self.config_snapshot.gray_zero_values;
        self.mutate_config(|config| config.gray_zero_values = next);
    }

    /// Flip desktop-notification delivery in the shell alert policy
    /// and persist the same field GPUI writes.
    pub fn toggle_notifications(&mut self) {
        let policy = self.shell.projection().alert_center.policy().clone();
        let next = !policy.enabled;
        self.shell.set_alert_policy(NotificationPolicy {
            enabled: next,
            ..policy
        });
        self.mutate_config(|config| config.notify_enabled = next);
    }

    /// Advance the quiet-hours start bound by one hour (equal bounds
    /// clear the window — the shared gate's semantics).
    pub fn cycle_quiet_start(&mut self) {
        self.cycle_quiet_bound(QuietBound::Start);
    }

    /// Advance the quiet-hours end bound by one hour.
    pub fn cycle_quiet_end(&mut self) {
        self.cycle_quiet_bound(QuietBound::End);
    }

    fn cycle_quiet_bound(&mut self, bound: QuietBound) {
        let current = self.shell.projection().alert_center.policy().clone();
        let hour = match (bound, current.quiet_hours) {
            (QuietBound::Start, Some(hours)) => hours.start_minutes / 60,
            (QuietBound::End, Some(hours)) => hours.end_minutes / 60,
            _ => 0,
        };
        let next = apply_quiet_hour_bound(current.quiet_hours, bound, ((hour + 1) % 24) as u8);
        self.shell.set_alert_policy(NotificationPolicy {
            quiet_hours: next,
            ..current
        });
        self.mutate_config(|config| {
            config.notify_quiet_hours = next.map(|hours| (hours.start_minutes, hours.end_minutes));
        });
    }

    /// Flip CPU graph/sidebar category visibility.
    pub fn toggle_show_cpu(&mut self) {
        let next = !self.config_snapshot.show_cpu;
        self.mutate_config(|config| config.show_cpu = next);
    }

    /// Flip memory graph/sidebar category visibility.
    pub fn toggle_show_memory(&mut self) {
        let next = !self.config_snapshot.show_memory;
        self.mutate_config(|config| config.show_memory = next);
    }

    /// Flip disk graph/sidebar category visibility.
    pub fn toggle_show_disks(&mut self) {
        let next = !self.config_snapshot.show_disks;
        self.mutate_config(|config| config.show_disks = next);
    }

    /// Flip network graph/sidebar category visibility.
    pub fn toggle_show_network(&mut self) {
        let next = !self.config_snapshot.show_network;
        self.mutate_config(|config| config.show_network = next);
    }

    /// Flip GPU graph/sidebar category visibility.
    pub fn toggle_show_gpus(&mut self) {
        let next = !self.config_snapshot.show_gpus;
        self.mutate_config(|config| config.show_gpus = next);
    }

    /// Flip wired-network category visibility.
    pub fn toggle_show_network_wired(&mut self) {
        let next = !self.config_snapshot.show_network_wired;
        self.mutate_config(|config| config.show_network_wired = next);
    }

    /// Flip wireless-network category visibility.
    pub fn toggle_show_network_wireless(&mut self) {
        let next = !self.config_snapshot.show_network_wireless;
        self.mutate_config(|config| config.show_network_wireless = next);
    }

    /// Flip VPN-network category visibility.
    pub fn toggle_show_network_vpn(&mut self) {
        let next = !self.config_snapshot.show_network_vpn;
        self.mutate_config(|config| config.show_network_vpn = next);
    }

    /// Flip virtual-network category visibility.
    pub fn toggle_show_network_virtual(&mut self) {
        let next = !self.config_snapshot.show_network_virtual;
        self.mutate_config(|config| config.show_network_virtual = next);
    }

    /// Flip other-network category visibility.
    pub fn toggle_show_network_other(&mut self) {
        let next = !self.config_snapshot.show_network_other;
        self.mutate_config(|config| config.show_network_other = next);
    }

    /// Advance the graph data-points preference to the next rung.
    pub fn cycle_graph_points(&mut self) {
        let current = self.config_snapshot.graph_data_points as usize;
        let next = CAPACITY_CHOICES
            .iter()
            .copied()
            .find(|step| *step > current)
            .unwrap_or(CAPACITY_CHOICES[0]);
        self.choose_setting(SettingsChoice::Capacity(next));
    }

    /// Flip sliding graph transitions (persisted pref; the NSH
    /// canvas redraws instantly, GPUI animates the transition).
    pub fn toggle_sliding_graphs(&mut self) {
        let next = !self.config_snapshot.sliding_graphs;
        self.mutate_config(|config| config.sliding_graphs = next);
    }

    /// Flip network dynamic peak scaling (persisted pref).
    pub fn toggle_network_dynamic_scaling(&mut self) {
        let next = !self.config_snapshot.network_dynamic_scaling;
        self.mutate_config(|config| config.network_dynamic_scaling = next);
    }

    /// Flip the memory quantity between bytes and bits.
    pub fn toggle_memory_use_bytes(&mut self) {
        let next = !self.config_snapshot.memory_use_bytes;
        self.mutate_config(|config| config.memory_use_bytes = next);
    }

    /// Flip the memory quantity between base-2 and base-10.
    pub fn toggle_memory_use_base2(&mut self) {
        let next = !self.config_snapshot.memory_use_base2;
        self.mutate_config(|config| config.memory_use_base2 = next);
    }

    /// Flip the drive quantity between bytes and bits.
    pub fn toggle_drive_use_bytes(&mut self) {
        let next = !self.config_snapshot.drive_use_bytes;
        self.mutate_config(|config| config.drive_use_bytes = next);
    }

    /// Flip the drive quantity between base-2 and base-10.
    pub fn toggle_drive_use_base2(&mut self) {
        let next = !self.config_snapshot.drive_use_base2;
        self.mutate_config(|config| config.drive_use_base2 = next);
    }

    /// Flip the network quantity between bytes and bits.
    pub fn toggle_network_use_bytes(&mut self) {
        let next = !self.config_snapshot.network_use_bytes;
        self.mutate_config(|config| config.network_use_bytes = next);
    }

    /// Flip the network quantity between base-2 and base-10.
    pub fn toggle_network_use_base2(&mut self) {
        let next = !self.config_snapshot.network_use_base2;
        self.mutate_config(|config| config.network_use_base2 = next);
    }

    /// Authorize the permission-center row at `index` (fresh rows are
    /// recomputed from the shared shell inputs; the row's own action
    /// effect queues through the platform seam).
    pub fn authorize_privilege(&mut self, index: usize) {
        let rows = PrivilegeCenterInputs::from_shell(&self.shell).rows();
        if let Some(action) = rows.get(index).and_then(|row| row.action.as_ref()) {
            let effect = action.effect();
            self.queue(Some(effect));
        }
    }
}

/// Persisted `last_page` token for one shell page (GPUI's page
/// vocabulary; Containers is a GPUI-only surface with no shell page).
pub(super) fn page_token(page: AppPage) -> &'static str {
    match page {
        AppPage::Performance => "performance",
        AppPage::Applications => "apps",
        AppPage::Services => "services",
        AppPage::System => "system",
        AppPage::Startup => "startup",
        AppPage::Users => "users",
        AppPage::AppHistory => "app-history",
    }
}

/// Parse a persisted page token; unknown/empty falls back to
/// Performance (the cold-start default), mirroring GPUI.
pub(super) fn page_from_token(token: &str) -> AppPage {
    match token.trim() {
        "apps" => AppPage::Applications,
        "services" => AppPage::Services,
        "system" => AppPage::System,
        "startup" => AppPage::Startup,
        "users" => AppPage::Users,
        "app-history" => AppPage::AppHistory,
        _ => AppPage::Performance,
    }
}

/// Resolve the startup page from persisted policy: fixed policies win,
/// otherwise remember the last page (owner token vocabulary).
pub(super) fn resolve_startup_page(config: &Config) -> AppPage {
    use taskforest_core::core::config::{STARTUP_PAGE_PERFORMANCE, STARTUP_PAGE_PROCESSES};
    match config.startup_page.trim() {
        STARTUP_PAGE_PERFORMANCE => AppPage::Performance,
        STARTUP_PAGE_PROCESSES => AppPage::Applications,
        _ => page_from_token(&config.last_page),
    }
}
