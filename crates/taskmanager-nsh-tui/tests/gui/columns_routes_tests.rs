//! test-intent: behavior
//! Real native NSH cells, keyboard/pointer columns and search ownership.

use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use taskmanager_application::i18n::t;
use unicode_width::UnicodeWidthStr;

use super::Screen;

#[test]
fn native_columns_picker_uses_same_slot_and_does_not_steal_search_letters() {
    let mut screen = Screen::demo(80, 18);
    screen.showing(t("tab.apps"));
    screen.key(KeyCode::Char('/'));
    screen.showing(t("search.processes"));
    for ch in ['z', 'e', 'd'] {
        screen.key(KeyCode::Char(ch));
    }
    screen.chord(KeyCode::Char('C'), KeyModifiers::SHIFT);
    let typed = screen.showing(t("proc.no_processes_match"));
    assert!(!typed.starts_with(t("proc.choose_columns")));
    screen.key(KeyCode::Esc);
    screen.showing(t("proc.mode_category_tree"));
    screen.chord(KeyCode::Char('C'), KeyModifiers::SHIFT);
    let user = t("common.user");
    let visible = format!("▸ {user}");
    let hidden = format!("□ {user}");
    let caption = t("proc.choose_columns");
    let picked = screen.until(caption, |frame, _| frame.starts_with(caption));
    assert!(picked.contains(&visible), "{picked}");

    // The toolbar reuses native keyboard focus and skips fixed columns:
    // Tab enters on the first enabled column; Enter toggles the owner.
    screen.key(KeyCode::Tab);
    screen.key(KeyCode::Enter);
    let changed = screen.showing(&hidden);
    assert!(changed.contains(caption) && !changed.contains(&visible));
    screen.terminal.backend_mut().resize(44, 8);
    let narrow = screen.showing(&hidden);
    let (row, column) = narrow
        .lines()
        .enumerate()
        .find_map(|(row, line)| line.find(&hidden).map(|at| (row, line[..at].width())))
        .expect("visible User control");
    screen.click(
        u16::try_from(column).expect("visible column"),
        u16::try_from(row).expect("visible row"),
    );
    assert!(screen.showing(&visible).contains(caption));
    screen.key(KeyCode::Esc);
    let page = screen.showing(t("tab.apps"));
    assert!(!page.starts_with(caption));
}

#[test]
fn native_column_pick_reorder_keeps_keyboard_focus_and_updates_the_cells() {
    let mut screen = Screen::demo(180, 24);
    screen.showing(t("tab.apps"));
    screen.chord(KeyCode::Char('C'), KeyModifiers::SHIFT);
    let title = t("proc.choose_columns");
    let user = format!("▸ {}", t("common.user"));
    let threads = format!("▸ {}", t("common.threads"));
    let start = format!("▸ {}", t("proc.start"));
    let before = |frame: &str, a: &str, b: &str| {
        frame.find(a).zip(frame.find(b)).is_some_and(|(a, b)| a < b)
    };
    screen.until(title, |frame, _| before(frame, &user, &threads));
    screen.key(KeyCode::Tab);
    screen.key(KeyCode::Right);
    screen.until(title, |frame, _| before(frame, &threads, &user));
    // The same focused User control survives the keyed layout movement.
    screen.key(KeyCode::Right);
    screen.until(title, |frame, _| before(frame, &start, &user));

    screen.key(KeyCode::Esc);
    screen.until(t("tab.apps"), |frame, _| {
        frame.lines().any(|line| {
            before(line, t("common.threads"), t("common.user"))
                && before(line, t("proc.start"), t("common.user"))
        })
    });
}
