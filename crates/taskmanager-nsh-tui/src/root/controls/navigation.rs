//! Page and scroll navigation for the terminal control lane.

use taskmanager_nsh_surface::bridge::{
    PageKind, ProcessView, SYSTEM_SECTIONS, SystemIntent, ViewModel, section_token,
};

use super::super::navigation::step;
use super::super::{Controls, active_device};
use super::lookup::shell_motion;

impl Controls {
    pub(in crate::root) fn navigate(&self, model: &ViewModel, key: &str) {
        if matches!(key, "pageup" | "pagedown")
            && matches!(model.page, PageKind::Performance | PageKind::System)
        {
            return self.scroll(key);
        }
        self.offset.set(0);
        let slots = self.frame.with_untracked(|f| f.list_rows.max(1));
        self.apply(|session| match model.page {
            PageKind::Applications if model.process_view == ProcessView::Tree => {
                if let Some(key) = shell_motion(key) {
                    session.navigate_process_tree(key, slots);
                }
            }
            PageKind::Applications if matches!(key, "pageup" | "pagedown") => {
                session.page_processes_by(key == "pagedown", slots);
            }
            PageKind::Applications => {
                let Some(key) = shell_motion(key) else { return };
                session.handle_key(key, false, false, false, false);
            }
            PageKind::System => {
                let current = SYSTEM_SECTIONS
                    .iter()
                    .position(|s| section_token(*s) == model.system_section)
                    .unwrap_or_default();
                let index = match key {
                    "up" => (current + SYSTEM_SECTIONS.len() - 1) % SYSTEM_SECTIONS.len(),
                    "down" => (current + 1) % SYSTEM_SECTIONS.len(),
                    _ => step(current, key, slots, SYSTEM_SECTIONS.len()),
                };
                session.system_intent(SystemIntent::Section(SYSTEM_SECTIONS[index]));
            }
            PageKind::Performance => {
                let rows = &model.sidebar_devices;
                let current = rows
                    .iter()
                    .position(|row| Some(row.key.as_str()) == active_device(model));
                let index = current.map_or(0, |at| step(at, key, slots, rows.len()));
                if let Some(device) = rows.get(index) {
                    session.select_device(&device.key);
                }
            }
            PageKind::Startup | PageKind::Users | PageKind::Services => {
                if let Some(key) = shell_motion(key) {
                    session.navigate_inventory(key, slots);
                }
            }
            PageKind::AppHistory | PageKind::Other => {}
        });
    }

    pub(in crate::root) fn scroll(&self, key: &str) {
        let (at, slots) = self
            .frame
            .with_untracked(|f| (f.offset, f.document_rows.max(1)));
        self.offset.set(step(at, key, slots, usize::MAX));
    }
}
