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

use super::Session;
use taskforest_core::config::Config;
use taskmanager_application::AppPage;
use taskmanager_shell::presentation::privilege_center::PrivilegeCenterInputs;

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
        self.mutate_config(|config| config.mode = next.config_token().to_owned());
    }

    /// Flip the high-contrast accessibility axis.
    pub fn toggle_high_contrast(&mut self) {
        let next = !self.config_snapshot.hc;
        self.mutate_config(|config| config.hc = next);
    }

    /// Advance the collector refresh interval to the next rung.
    pub fn cycle_refresh(&mut self) {
        const LADDER_MS: [u64; 6] = [500, 1000, 1500, 2000, 3000, 5000];
        let current = self.config_snapshot.refresh_ms;
        let next = LADDER_MS
            .iter()
            .copied()
            .find(|step| *step > current)
            .unwrap_or(LADDER_MS[0]);
        self.shell
            .set_telemetry_interval(TelemetryInterval::clamped(Duration::from_millis(next)));
        self.mutate_config(|config| config.refresh_ms = next);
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
        const LADDER: [u32; 5] = [60, 120, 240, 360, 600];
        let current = self.config_snapshot.graph_data_points.clamp(10, 600);
        let next = LADDER
            .iter()
            .copied()
            .find(|step| *step > current)
            .unwrap_or(LADDER[0]);
        self.mutate_config(|config| config.graph_data_points = next);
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
