//! Resolved frontend dependency-closure guards.
//!
//! Direct workspace allowlists are necessary but insufficient: a neutral
//! workspace crate can still pull a toolkit through another workspace crate.
//! These checks ask Cargo for the actual production tree for each product
//! shape and guard the resolved closure, including external packages.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn cargo_tree_packages(package: &str, edges: &str, all_targets: bool) -> Option<BTreeSet<String>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut command = Command::new(cargo);
    command.current_dir(repository()).args([
        "tree",
        "--locked",
        "--package",
        package,
        "--edges",
        edges,
        "--prefix",
        "none",
        "--format",
        "{p}",
        "--color",
        "never",
    ]);
    if all_targets {
        command.args(["--target", "all"]);
    }

    let output = match command.output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping dependency-closure check: cargo is unavailable: {error}");
            return None;
        }
        Err(error) => panic!("failed to invoke cargo tree for {package}: {error}"),
    };

    assert!(
        output.status.success(),
        "cargo tree failed for {package}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .map(ToOwned::to_owned)
            .collect(),
    )
}

#[test]
fn frontend_production_closures_match_toolkit_boundaries() {
    // ADR-051: a frontend is a product crate, not a feature. Each product's
    // closure is its manifest, resolved without feature simulation: the GPUI
    // product must contain its toolkit, and every other product must be
    // provably gpui-free.
    let forbidden_for_non_gpui = [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "taskmanager-gpui",
        "taskmanager-ui",
    ];

    for (package, expects_gpui) in [
        ("taskmanager-gpui", true),
        ("taskmanager-iced", false),
        ("taskmanager-tui", false),
        ("taskmanager-bevy-ui", false),
    ] {
        let Some(closure) = cargo_tree_packages(package, "no-dev", false) else {
            return;
        };

        if expects_gpui {
            for toolkit in ["gpui", "gpui_platform"] {
                assert!(
                    closure.contains(toolkit),
                    "GPUI product closure lost {toolkit}: {closure:?}"
                );
            }
            assert!(
                closure.contains("taskmanager-ui"),
                "GPUI product closure lost taskmanager-ui: {closure:?}"
            );
            for retired_lineage in ["gpui-kit", "gpui-pre"] {
                assert!(
                    !closure.contains(retired_lineage),
                    "GPUI product closure unexpectedly reached retired {retired_lineage}: {closure:?}"
                );
            }
        } else {
            for forbidden in forbidden_for_non_gpui {
                assert!(
                    !closure.contains(forbidden),
                    "{package} production closure reached forbidden {forbidden}: {closure:?}"
                );
            }
        }
    }
}

#[test]
fn neutral_assets_have_no_toolkit_in_their_production_closure() {
    let Some(closure) = cargo_tree_packages("taskmanager-assets", "no-dev", false) else {
        return;
    };
    for forbidden in [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "iced",
        "ratatui",
    ] {
        assert!(
            !closure.contains(forbidden),
            "neutral assets reached forbidden {forbidden}: {closure:?}"
        );
    }
}

#[test]
fn frontend_all_target_dev_closures_match_toolkit_boundaries() {
    let forbidden_for_non_gpui = [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "taskmanager-gpui",
        "taskmanager-ui",
    ];

    for (package, expects_gpui) in [
        ("taskmanager-gpui", true),
        ("taskmanager-iced", false),
        ("taskmanager-tui", false),
        ("taskmanager-bevy-ui", false),
    ] {
        let Some(closure) = cargo_tree_packages(package, "all", true) else {
            return;
        };

        if expects_gpui {
            for toolkit in ["gpui", "gpui_platform"] {
                assert!(
                    closure.contains(toolkit),
                    "GPUI all-target dev closure lost {toolkit}: {closure:?}"
                );
            }
            assert!(
                closure.contains("taskmanager-gpui"),
                "GPUI all-target dev closure lost taskmanager-gpui: {closure:?}"
            );
            for retired_lineage in ["gpui-kit", "gpui-pre"] {
                assert!(
                    !closure.contains(retired_lineage),
                    "GPUI all-target dev closure unexpectedly reached retired {retired_lineage}: {closure:?}"
                );
            }
        } else {
            for forbidden in forbidden_for_non_gpui {
                assert!(
                    !closure.contains(forbidden),
                    "{package} all-target dev closure reached forbidden {forbidden}: {closure:?}"
                );
            }
        }
    }
}

#[test]
fn neutral_assets_have_no_toolkit_in_their_all_target_dev_closure() {
    let Some(closure) = cargo_tree_packages("taskmanager-assets", "all", true) else {
        return;
    };
    for forbidden in [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "iced",
        "ratatui",
        "taskmanager-gpui",
        "taskmanager-ui",
        "taskmanager-icons",
    ] {
        assert!(
            !closure.contains(forbidden),
            "neutral assets all-target dev closure reached forbidden {forbidden}: {closure:?}"
        );
    }
}

#[test]
fn bevy_frontend_closures_keep_the_read_only_composition_boundary() {
    let required = [
        "taskmanager-bevy-ui",
        "taskmanager-application",
        "taskmanager-app-host",
        "taskmanager-shell",
        "taskmanager-theme",
        "taskmanager-ui-contract",
        "taskmanager-assets",
        "bevy",
        "bevy_ui",
        "bevy_ui_widgets",
        "bevy_scene",
    ];
    let forbidden = [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "iced",
        "ratatui",
        "taskmanager-gpui",
        "taskmanager-iced",
        "taskmanager-tui",
    ];

    for (edges, all_targets) in [("no-dev", false), ("all", true)] {
        let Some(closure) = cargo_tree_packages("taskmanager-bevy-ui", edges, all_targets) else {
            return;
        };
        for package in required {
            assert!(
                closure.contains(package),
                "Bevy {edges} closure lost required package {package}: {closure:?}"
            );
        }
        for package in forbidden {
            assert!(
                !closure.contains(package),
                "Bevy {edges} closure reached peer toolkit {package}: {closure:?}"
            );
        }
    }
}

#[test]
fn all_gui_frontends_strictly_exclude_x11_in_production_closure() {
    // Architectural charter: GUI frontends on Linux strictly support Wayland only.
    // X11 is deprecated and excluded from production closures; terminal environments
    // are served by taskforest-t. ADR-065 exception: taskmanager-nsh is not
    // listed — gpui-fast-platform links x11rb through the GPUI host layer.
    let forbidden_x11 = [
        "x11",
        "x11rb",
        "x11rb-protocol",
        "x11-dl",
        "x11-clipboard",
        "libx11",
        "xcb",
    ];

    for package in [
        "taskmanager-gpui",
        "taskmanager-iced",
        "taskmanager-bevy-ui",
    ] {
        let Some(closure) = cargo_tree_packages(package, "no-dev", false) else {
            return;
        };
        for forbidden in forbidden_x11 {
            assert!(
                !closure.contains(forbidden),
                "{package} production closure reached forbidden X11 crate {forbidden}: {closure:?}"
            );
        }
    }
}

#[test]
fn nsh_frontend_closure_is_gpui_fast_hosted_and_gpui_pre_free() {
    // ADR-065: GPUI serves NSH through gpui-fast (`nsh-platform-gpui`).
    // The NSH product must carry the NSH/gpui-fast host chain and must not
    // reach the gpui-pre lineage, sibling frontend products, or the
    // JS/webview runtime parts (pure-Rust root, default-features off).
    let required = [
        "taskmanager-nsh",
        "taskmanager-nsh-surface",
        "nsh-platform-gpui",
        "nsh-core",
        "nsh-base",
        "gpui-fast",
        "taskmanager-cli",
        "taskmanager-app-host",
        "taskmanager-application",
        "taskmanager-shell",
        "taskforest-core",
        "zhuge-ui-core",
        "taskmanager-theme",
        "taskmanager-assets",
    ];
    let forbidden = [
        "gpui",
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-pre",
        "gpui-base",
        "gpui-component",
        "taskmanager-gpui",
        "taskmanager-ui",
        "taskmanager-iced",
        "taskmanager-tui",
        "taskmanager-bevy-ui",
        "webkit6",
        "gtk4",
        "nsh-updater",
        "nsh-platform-tui",
        "taskmanager-nsh-tui",
        "ratatui",
    ];
    // The all-targets dev graph (`--edges all`) also traverses dev edges
    // of dependencies: gpui-fast's own dev graph reaches gpui-pre. The
    // gpui-pre lineage ban therefore applies at full strength to the
    // production closure; the dev graph keeps the bans that must hold
    // regardless of edge kind.
    let dev_forbidden = [
        "gpui_platform",
        "gpui_platform_linux",
        "gpui-kit",
        "gpui-base",
        "gpui-component",
        "taskmanager-gpui",
        "taskmanager-ui",
        "taskmanager-iced",
        "taskmanager-tui",
        "taskmanager-bevy-ui",
        "webkit6",
        "gtk4",
        "nsh-updater",
        "nsh-platform-tui",
        "taskmanager-nsh-tui",
        "ratatui",
    ];

    for (edges, all_targets) in [("no-dev", false), ("all", true)] {
        let Some(closure) = cargo_tree_packages("taskmanager-nsh", edges, all_targets) else {
            return;
        };
        for package in required {
            assert!(
                closure.contains(package),
                "NSH {edges} closure lost required package {package}: {closure:?}"
            );
        }
        let banned: &[&str] = if all_targets {
            &dev_forbidden
        } else {
            &forbidden
        };
        for package in banned.iter().copied() {
            assert!(
                !closure.contains(package),
                "NSH {edges} closure reached forbidden package {package}: {closure:?}"
            );
        }
    }
}

#[test]
fn nsh_surface_has_no_host_and_terminal_never_selects_a_window_backend() {
    // Ask about each product separately: a workspace build unifies features
    // and could conceal a terminal-only dependency on an installed toolkit.
    for (edges, all_targets) in [("no-dev", false), ("all", true)] {
        for (package, terminal) in [
            ("taskmanager-nsh-surface", false),
            ("taskmanager-nsh-tui", true),
        ] {
            let Some(closure) = cargo_tree_packages(package, edges, all_targets) else {
                return;
            };
            for required in [
                "nsh-core",
                "taskmanager-nsh-surface",
                "taskmanager-app-host",
                "taskmanager-application",
                "taskmanager-shell",
                "taskmanager-theme",
                "taskmanager-ui-contract",
            ] {
                assert!(
                    closure.contains(required),
                    "{package} {edges} lost the shared owner {required}"
                );
            }
            for backend in [
                "taskmanager-cli",
                "nsh-engine",
                "nsh-platform-tui",
                "ratatui",
                "crossterm",
            ] {
                assert_eq!(
                    closure.contains(backend),
                    terminal,
                    "{package} {edges}: only the terminal host should select {backend}"
                );
            }
            for forbidden in [
                "taskmanager-nsh",
                "taskmanager-tui",
                "taskmanager-gpui",
                "taskmanager-bevy-ui",
                "taskmanager-iced",
                "nsh-platform-gpui",
                "gpui",
                "gpui-fast",
                "gpui-pre",
                "gtk4",
                "webkit6",
                "x11rb",
                "nsh-updater",
                "rquickjs",
            ] {
                assert!(
                    !closure.contains(forbidden),
                    "{package} {edges} reached forbidden host dependency {forbidden}"
                );
            }
        }
    }
}
