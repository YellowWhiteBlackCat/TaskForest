//! Shared terminal viewport motion helpers.

use taskmanager_application::AppPage;

use super::PageKind;
use taskmanager_nsh_surface::ui::navigation::active_page;

pub(super) fn step(at: usize, key: &str, page: usize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    if at >= len {
        return if key == "end" { last } else { 0 };
    }
    match key {
        "up" => at.saturating_sub(1),
        "down" => at.saturating_add(1),
        "home" => 0,
        "end" => last,
        "pageup" => at.saturating_sub(page),
        "pagedown" => at.saturating_add(page),
        _ => at,
    }
    .min(last)
}

pub(super) fn adjacent_page(page: PageKind, next: bool) -> AppPage {
    let pages = AppPage::ALL;
    let current = pages
        .iter()
        .position(|p| Some(*p) == active_page(page))
        .unwrap_or_default();
    let delta = if next { 1 } else { pages.len() - 1 };
    pages[(current + delta) % pages.len()]
}
