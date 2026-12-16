//! Settings-surface completeness census (Stage 28 audit): every
//! GPUI settings axis binds in NSH — each toggle flips its owner
//! config field and each cycle advances its token, read back through
//! the settings projection rather than source text.

use crate::bridge::{Session, SettingsInfo};

fn info(session: &Session) -> SettingsInfo {
    session.view_model().settings.expect("settings open")
}

#[test]
fn every_settings_axis_toggles_or_cycles_through_the_projection() {
    let mut session = Session::demo();
    session.open_settings();
    let before = info(&session);

    // Boolean axes flip exactly.
    session.toggle_high_contrast();
    assert_eq!(info(&session).high_contrast, !before.high_contrast);
    session.toggle_gray_zero_values();
    assert_eq!(info(&session).gray_zero_values, !before.gray_zero_values);
    session.toggle_notifications();
    assert_eq!(info(&session).notify_enabled, !before.notify_enabled);
    session.toggle_sliding_graphs();
    assert_eq!(info(&session).sliding_graphs, !before.sliding_graphs);
    session.toggle_network_dynamic_scaling();
    assert_eq!(
        info(&session).network_dynamic_scaling,
        !before.network_dynamic_scaling
    );
    session.toggle_history_persistence();
    assert_eq!(
        info(&session).history_persistence,
        !before.history_persistence
    );

    // Device-category visibility axes (ten) flip exactly.
    session.toggle_show_cpu();
    assert_eq!(info(&session).show_cpu, !before.show_cpu);
    session.toggle_show_memory();
    assert_eq!(info(&session).show_memory, !before.show_memory);
    session.toggle_show_disks();
    assert_eq!(info(&session).show_disks, !before.show_disks);
    session.toggle_show_network();
    assert_eq!(info(&session).show_network, !before.show_network);
    session.toggle_show_gpus();
    assert_eq!(info(&session).show_gpus, !before.show_gpus);
    session.toggle_show_network_wired();
    assert_eq!(
        info(&session).show_network_wired,
        !before.show_network_wired
    );
    session.toggle_show_network_wireless();
    assert_eq!(
        info(&session).show_network_wireless,
        !before.show_network_wireless
    );
    session.toggle_show_network_vpn();
    assert_eq!(info(&session).show_network_vpn, !before.show_network_vpn);
    session.toggle_show_network_virtual();
    assert_eq!(
        info(&session).show_network_virtual,
        !before.show_network_virtual
    );
    session.toggle_show_network_other();
    assert_eq!(
        info(&session).show_network_other,
        !before.show_network_other
    );

    // Unit axes (six) flip exactly.
    session.toggle_memory_use_bytes();
    assert_eq!(info(&session).mem_use_bytes, !before.mem_use_bytes);
    session.toggle_memory_use_base2();
    assert_eq!(info(&session).mem_use_base2, !before.mem_use_base2);
    session.toggle_drive_use_bytes();
    assert_eq!(info(&session).drive_use_bytes, !before.drive_use_bytes);
    session.toggle_drive_use_base2();
    assert_eq!(info(&session).drive_use_base2, !before.drive_use_base2);
    session.toggle_network_use_bytes();
    assert_eq!(info(&session).network_use_bytes, !before.network_use_bytes);
    session.toggle_network_use_base2();
    assert_eq!(info(&session).network_use_base2, !before.network_use_base2);

    // Cycle axes advance their owner tokens.
    session.toggle_language();
    assert_ne!(info(&session).language, before.language);
    session.cycle_skin();
    assert_ne!(info(&session).skin, before.skin);
    session.cycle_ui_font();
    assert_ne!(info(&session).ui_font, before.ui_font);
    session.cycle_mono_font();
    assert_ne!(info(&session).mono_font, before.mono_font);
    session.cycle_text_rendering();
    assert_ne!(info(&session).text_rendering, before.text_rendering);
    session.cycle_ui_size();
    assert_ne!(info(&session).ui_size, before.ui_size);
    session.cycle_density();
    assert_ne!(info(&session).density, before.density);
    session.cycle_motion();
    assert_ne!(info(&session).motion, before.motion);
    session.cycle_mode();
    assert_ne!(info(&session).mode, before.mode);
    session.cycle_refresh();
    assert_ne!(info(&session).refresh_ms, before.refresh_ms);
    session.cycle_window_decorations();
    assert_ne!(info(&session).window_decorations, before.window_decorations);
    session.cycle_startup_page();
    assert_ne!(info(&session).startup_page, before.startup_page);
    session.cycle_graph_points();
    assert_ne!(info(&session).graph_data_points, before.graph_data_points);

    // Quiet hours: cycling a bound materializes then advances the window.
    session.cycle_quiet_start();
    let quiet = info(&session).quiet_hours.expect("quiet window set");
    session.cycle_quiet_end();
    assert_ne!(info(&session).quiet_hours, Some(quiet));
}

#[test]
fn shared_settings_choice_writes_only_while_the_owner_panel_is_open() {
    use crate::bridge::Session;
    use crate::bridge::settings_axes::{SettingsAction, SettingsChoice};
    use taskmanager_theme::{LightDark, ModePreference};
    use taskmanager_ui_contract::presentation::settings::{CAPACITY_CHOICES, REFRESH_CHOICES_MS};

    let mut session = Session::demo();
    session.open_settings();
    let before = session.view_model().settings.expect("Settings");
    let interval = REFRESH_CHOICES_MS
        .into_iter()
        .find(|step| *step != before.refresh_ms)
        .expect("alternate refresh step");
    let pick_interval = SettingsAction::Choose(SettingsChoice::Refresh(interval));
    session.close_settings();
    pick_interval.apply(&mut session);
    session.open_settings();
    assert_eq!(
        session
            .view_model()
            .settings
            .expect("Settings reopened")
            .refresh_ms,
        before.refresh_ms
    );

    pick_interval.apply(&mut session);
    SettingsAction::Choose(SettingsChoice::Mode(ModePreference::Explicit(
        LightDark::Dark,
    )))
    .apply(&mut session);
    let points = CAPACITY_CHOICES
        .into_iter()
        .find(|steps| u32::try_from(*steps) != Ok(before.graph_data_points))
        .expect("alternate graph step");
    SettingsAction::Choose(SettingsChoice::Capacity(points)).apply(&mut session);
    SettingsAction::Adjust(Session::toggle_high_contrast).apply(&mut session);
    let current = session
        .view_model()
        .settings
        .expect("republished owner settings");
    assert_eq!(current.refresh_ms, interval);
    assert_eq!(
        ModePreference::from_config_token(&current.mode),
        ModePreference::Explicit(LightDark::Dark)
    );
    assert_eq!(usize::try_from(current.graph_data_points), Ok(points));
    assert_ne!(current.high_contrast, before.high_contrast);
    SettingsAction::Choose(SettingsChoice::Refresh(u64::MAX)).apply(&mut session);
    assert_eq!(
        session
            .view_model()
            .settings
            .expect("live settings")
            .refresh_ms,
        interval
    );
}
