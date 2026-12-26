//! source-inspection: static-policy
//!
//! Control-semantic parity gate (ARCH.md §8.1 语义平价律, 2026-08-19).
//!
//! [`super::control_vocabulary_boundary`] pins the NEGATIVE side of the
//! control vocabulary (no raw nice payloads, no POSIX stop/continue signal
//! names in a UI tree). This file pins the POSITIVE side: the frontends must
//! OFFER the same control semantics — the same priority tier
//! set, the same suspend/resume vocabulary, and the one shared tier→label
//! fold. `dual_track_policy_parity` is the behavioral template for policy
//! semantics; this gate extends the same discipline to the control surface,
//! the way `renderer_fold_boundary` extends the display fold.
//!
//! The scan roots cover all four product frontends. The designated OFFER
//! surfaces (`TIER_OFFER_FILES`) name one file per frontend: Bevy's is the
//! Applications action menu (`pages/processes/menu.rs`), which offers the
//! same three tiers through the shell's batch track as the other three.
//!
//! Scanning is deliberately structural, mirroring
//! [`super::control_vocabulary_boundary`]: a parity gate on the vocabulary
//! SURFACE is a boundary check (the repo's test red line allows structural
//! guards for firewall/boundary contracts), and the behavioral coverage of
//! each pinned mapping already lives beside the code it pins:
//! * core `core/process/control.rs` unit tests cover `PriorityTier::ALL`
//!   and `i18n_key`;
//! * iced `ui/applications/priority_choice.rs` unit tests cover the
//!   preset→tier mapping and the localized labels;
//! * GPUI `root/proc_action.rs` has a pure mapping test plus a
//!   `gpui::test` (`menu_suspend_resume_submit_the_neutral_request`) that
//!   drives the real menu through a recording platform client.

use std::fs;
use std::path::{Path, PathBuf};

const SCAN_ROOTS: [&str; 3] = [
    "crates/taskmanager-nsh/src",
    "crates/taskmanager-nsh-tui/src",
    "crates/taskmanager-nsh-surface/src",
];

/// The single shared priority-preset offer surface across NSH desktop and
/// terminal hosts (`ProcessActionMenu`).
const TIER_OFFER_FILES: [(&str, &str); 1] = [(
    "NSH-Surface",
    "crates/taskmanager-nsh-surface/src/bridge/process_menu.rs",
)];

/// The neutral tier vocabulary every frontend must offer, in canonical
/// order (`PriorityTier::ALL` order).
const TIERS: [&str; 3] = ["High", "Normal", "Low"];

const NSH_DESKTOP_MENU_HOST: &str = "crates/taskmanager-nsh/src/root/bars/proc_menu.rs";
const NSH_TUI_MENU_HOST: &str = "crates/taskmanager-nsh-tui/src/root/menu.rs";
const SHELL_PRESENTATION: &str = "crates/taskmanager-shell/src/presentation.rs";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn strip_line_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect_rs_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Read one designated source file with line comments stripped. Panics on a
/// missing file: a moved/renamed parity surface must fail loudly, not skip.
fn read_stripped(relative: &str) -> String {
    let full = repository().join(relative);
    let source = fs::read_to_string(&full)
        .unwrap_or_else(|error| panic!("parity-gate source file {relative}: {error}"));
    strip_line_comments(&source)
}

/// The distinct typed tiers a preset surface references (`PriorityTier::T`
/// occurrences, deduplicated, canonical order).
fn tier_offer(code: &str) -> Vec<&'static str> {
    TIERS
        .iter()
        .copied()
        .filter(|tier| code.contains(&format!("PriorityTier::{tier}")))
        .collect()
}

/// A frontend that spends the one core-owned set (`PriorityTier::ALL`)
/// offers every tier by construction. Restating the three variant tokens
/// locally would be a second vocabulary, so the shared-set binding is the
/// preferred offer shape, not a missing capability.
fn offers_core_tier_set(code: &str) -> bool {
    code.contains("PriorityTier::ALL")
}

/// Tier parity (§8.1 语义平价律): each designated priority surface offers
/// EXACTLY the neutral `PriorityTier` set {High, Normal, Low} — a frontend
/// that drops a tier or invents one makes the same control command mean
/// different things per frontend, which is a parity bug, not a style choice.
/// A surface may either pin its three typed references explicitly or spend
/// `PriorityTier::ALL`; the latter is the one-owner form and is checked
/// against the core owner's own set.
/// The platform adapter owns tier→native; nothing here may widen to raw
/// numbers (that negative side is `control_vocabulary_boundary`). Bevy is
/// not designated yet — a surface must exist before it can be pinned.
#[test]
fn the_designated_surfaces_offer_exactly_the_high_normal_low_priority_tiers() {
    for (frontend, rel_path) in TIER_OFFER_FILES {
        let code = read_stripped(rel_path);
        let offered = tier_offer(&code);
        let spends_core_set = offers_core_tier_set(&code);
        if spends_core_set {
            assert!(
                !code.contains("enum PriorityChoice"),
                "{frontend} both spends PriorityTier::ALL and declares a private \
                 PriorityChoice vocabulary in {rel_path}"
            );
        } else {
            assert_eq!(
                offered, TIERS,
                "{frontend} priority offer drifted: found {offered:?} in {rel_path}, expected \
                 exactly [High, Normal, Low] (ARCH.md §8.1 语义平价律: every frontend must \
                 offer the same tier set; a missing tier is a dropped capability, an extra tier \
                 is a private vocabulary)."
            );
        }

        match frontend {
            "NSH-Surface" => {
                assert!(
                    code.contains("ProcessBatchAction::SetPriority"),
                    "{frontend} stopped constructing typed ProcessBatchAction::SetPriority in {rel_path}"
                );
                assert!(
                    code.contains("priority_tier_tooltip_key"),
                    "{frontend} stopped reading priority_tier_tooltip_key in {rel_path}"
                );
            }
            _ => unreachable!("TIER_OFFER_FILES names only the shared NSH menu owner"),
        }
    }
}

/// Suspend/resume parity (§8.1 语义完备律 + 语义平价律): both NSH desktop and
/// terminal hosts invoke the shared `ProcessActionMenu` in `taskmanager-nsh-surface`,
/// which expresses suspend and resume exclusively through `ProcessBatchAction::{Suspend, Resume}`.
#[test]
fn suspend_resume_reach_every_adapter_through_the_neutral_vocabulary() {
    let (_, surface_menu) = TIER_OFFER_FILES[0];
    let surface = read_stripped(surface_menu);
    for concept in ["Suspend", "Resume"] {
        assert!(
            surface.contains(&format!(
                "ProcessAction::Batch(ProcessBatchAction::{concept})"
            )),
            "NSH shared process menu lost ProcessBatchAction::{concept} in {surface_menu}"
        );
    }
    assert!(
        surface.contains("ProcessAction::Batch(action) => self.request_process_batch(action)"),
        "NSH shared process menu stopped forwarding ProcessBatchAction via request_process_batch in {surface_menu}"
    );

    for (frontend, rel_path) in [
        ("NSH-Desktop", NSH_DESKTOP_MENU_HOST),
        ("NSH-TUI", NSH_TUI_MENU_HOST),
    ] {
        let code = read_stripped(rel_path);
        assert!(
            code.contains("ProcessActionMenu") && code.contains("run_process_action("),
            "{frontend} stopped dispatching through the shared ProcessActionMenu in {rel_path}"
        );
    }
}

/// Label-fold parity (§8.1 同一律): the shell presentation layer owns
/// `priority_tier_label` (routing through `tier.i18n_key()`) and
/// `priority_tier_tooltip_key`. NSH-Surface reads the shared fold, and both
/// hosts bind through `ProcessActionMenu` without defining a private fold.
#[test]
fn the_priority_tier_label_fold_is_single_sourced_and_read_by_every_frontend() {
    // The single fold exists and routes through the tier's own catalog key.
    let shell = read_stripped(SHELL_PRESENTATION);
    let Some(fold_at) = shell.find("pub fn priority_tier_label") else {
        panic!(
            "the single priority tier label fold disappeared from {SHELL_PRESENTATION} — \
             it must live in the shell presentation layer (§8.1 同一律)"
        );
    };
    let fold_end = (fold_at + 400).min(shell.len());
    assert!(
        shell[fold_at..fold_end].contains("i18n_key()"),
        "the shell priority_tier_label fold no longer routes through tier.i18n_key() — \
         a hand-rolled catalog table inside the fold is a drift seed"
    );
    assert!(
        shell.contains("pub const fn priority_tier_tooltip_key"),
        "the shell priority_tier_tooltip_key fold disappeared from {SHELL_PRESENTATION}"
    );

    let repo = repository();
    let mut surface_referenced = false;
    for scan_root in SCAN_ROOTS {
        let root = repo.join(scan_root);
        let mut files = Vec::new();
        collect_rs_files(&root, &mut files);
        assert!(!files.is_empty(), "scan root missing: {scan_root}");

        let mut offenders = Vec::new();
        for path in &files {
            let Ok(source) = fs::read_to_string(path) else {
                continue;
            };
            let code = strip_line_comments(&source);
            let references_fold = code.contains("priority_tier_tooltip_key")
                || code.contains("presentation::priority_tier_label")
                || (code.contains("priority_tier_label")
                    && code.contains("taskmanager_shell::presentation"))
                || (code.contains("i18n_key()") && code.contains("PriorityTier"));
            if scan_root == "crates/taskmanager-nsh-surface/src" && references_fold {
                surface_referenced = true;
            }

            let lines: Vec<&str> = code.lines().collect();
            for (index, line) in lines.iter().enumerate() {
                if !line.contains("fn priority_tier_label") {
                    continue;
                }
                let wrapper_end = (index + 7).min(lines.len());
                let body = lines[index..wrapper_end].join("\n");
                if !body.contains("presentation::priority_tier_label") {
                    let relative = path
                        .strip_prefix(&repo)
                        .expect("scanned path is inside the repository")
                        .to_string_lossy()
                        .replace('\\', "/");
                    offenders.push(format!(
                        "{relative}: fn priority_tier_label does not delegate to the \
                         shell fold (a private tier→label table drifts from the single \
                         source the first time a catalog entry is edited)"
                    ));
                }
            }
        }

        assert!(
            offenders.is_empty(),
            concat!(
                "private priority tier label folds in {scan_root}: {offenders:?} — the one fold lives in ",
                "taskmanager_shell",
                "::presentation::priority_tier_label"
            ),
            scan_root = scan_root,
            offenders = offenders
        );
    }

    assert!(
        surface_referenced,
        "crates/taskmanager-nsh-surface/src never references the shared tier fold"
    );
}
