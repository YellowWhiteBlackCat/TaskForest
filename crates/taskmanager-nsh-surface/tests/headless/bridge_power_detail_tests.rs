//! CPU detail-page sleep-inhibitor rows, split from the main bridge detail
//! tests for the line guard.

use super::Session;

#[test]
fn cpu_detail_renders_sleep_inhibit_locks() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("cpu");
        let detail = session.view_model().perf_detail.expect("cpu detail");
        let rows: Vec<(String, Option<String>)> = detail
            .stats
            .iter()
            .skip_while(|row| row.label() != t("power.sleep_inhibitors"))
            .take(10)
            .map(|row| (row.label().to_owned(), row.value().map(ToOwned::to_owned)))
            .collect();
        assert_eq!(
            rows.len(),
            10,
            "header plus three compact rows per fixture lock"
        );
        assert_eq!(
            rows[0],
            (
                t("power.sleep_inhibitors").to_owned(),
                Some("1 block · 2 delay".to_owned()),
            ),
            "the header counts blocking and delaying locks over the audit"
        );
        assert_eq!(
            rows[1],
            ("block · sleep".to_owned(), Some("OpenCode".to_owned())),
            "blocking locks sort ahead of delays"
        );
        assert_eq!(
            rows[2],
            ("PID".to_owned(), Some("1161662 · UID 1000".to_owned())),
            "owning PID and UID are both attributed"
        );
        assert_eq!(
            rows[3],
            ("Why".to_owned(), Some("Active session".to_owned())),
            "the provider-reported reason is rendered"
        );
        assert_eq!(
            rows[4],
            ("delay · shutdown".to_owned(), Some("Chromium".to_owned()))
        );
        assert_eq!(
            rows[7],
            (
                "delay · sleep".to_owned(),
                Some("NetworkManager".to_owned())
            )
        );
    });
}

#[test]
fn cpu_detail_omits_sleep_inhibitors_when_the_source_is_unavailable() {
    use taskmanager_application::i18n::{Language, t, with_language};
    use taskmanager_shell::fixture::edit_snapshot;

    with_language(Language::En, || {
        let mut session = Session::demo();
        edit_snapshot(&mut session.shell, |snapshot| {
            snapshot.as_mut().expect("demo snapshot").sleep_inhibitors = None;
        });
        session.select_device("cpu");
        let detail = session.view_model().perf_detail.expect("cpu detail");
        assert!(
            detail
                .stats
                .iter()
                .all(|row| row.label() != t("power.sleep_inhibitors")),
            "unavailable inhibitor source renders no fabricated clean header"
        );
    });
}

#[test]
fn cpu_detail_renders_usb_runtime_pm_audit() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("cpu");
        let detail = session.view_model().perf_detail.expect("cpu detail");
        let rows: Vec<(String, Option<String>)> = detail
            .stats
            .iter()
            .skip_while(|row| row.label() != t("power.usb_pm"))
            .take(9)
            .map(|row| (row.label().to_owned(), row.value().map(ToOwned::to_owned)))
            .collect();
        assert_eq!(
            rows.len(),
            9,
            "header plus two compact rows per fixture device"
        );
        assert_eq!(
            rows[0],
            (
                t("power.usb_pm").to_owned(),
                Some("2 auto · 2 on".to_owned()),
            ),
            "summary counts kernel-managed and manual-on policies"
        );
        assert_eq!(
            rows[1],
            (
                "active · on".to_owned(),
                Some("Wireless Keyboard".to_owned())
            ),
            "manual-on active devices sort first with their product identity"
        );
        assert_eq!(
            rows[2],
            ("3-7".to_owned(), Some("3151:5006 · 2000 ms".to_owned())),
            "bus id pairs with vendor:product and autosuspend delay"
        );
        assert_eq!(
            rows[3],
            ("active · on".to_owned(), Some("Wireless Mouse".to_owned()))
        );
        assert_eq!(
            rows[5],
            (
                "suspended · auto".to_owned(),
                Some("Fingerprint Reader".to_owned())
            )
        );
        assert_eq!(
            rows[7],
            (
                "suspended · auto".to_owned(),
                Some("Integrated Camera".to_owned())
            )
        );
        assert_eq!(
            rows[8],
            ("3-5".to_owned(), Some("30c9:011a · 2000 ms".to_owned()))
        );
    });
}

#[test]
fn cpu_detail_renders_display_backlight_power() {
    use taskmanager_application::i18n::{Language, t, with_language};

    with_language(Language::En, || {
        let mut session = Session::demo();
        session.select_device("cpu");
        let detail = session.view_model().perf_detail.expect("cpu detail");
        let rows: Vec<(String, Option<String>)> = detail
            .stats
            .iter()
            .skip_while(|row| row.label() != t("power.backlight"))
            .take(3)
            .map(|row| (row.label().to_owned(), row.value().map(ToOwned::to_owned)))
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    t("power.backlight").to_owned(),
                    Some("est. 1.6 W".to_owned()),
                ),
                ("eDP-1".to_owned(), Some("34% · 60.0 Hz".to_owned())),
                (
                    t("power.backlight_power").to_owned(),
                    Some("on · est. 1.6 W".to_owned())
                ),
            ],
            "brightness, correlated refresh, and the labelled estimate render for the panel"
        );
    });
}

#[test]
fn cpu_detail_omits_display_backlight_when_the_source_is_unavailable() {
    use taskmanager_application::i18n::{Language, t, with_language};
    use taskmanager_shell::fixture::edit_snapshot;

    with_language(Language::En, || {
        let mut session = Session::demo();
        edit_snapshot(&mut session.shell, |snapshot| {
            snapshot.as_mut().expect("demo snapshot").display_backlights = None;
        });
        session.select_device("cpu");
        let detail = session.view_model().perf_detail.expect("cpu detail");
        assert!(
            detail
                .stats
                .iter()
                .all(|row| row.label() != t("power.backlight")),
            "an unavailable backlight source renders no fabricated clean header"
        );
    });
}
