//! Cell projection for the cgroup-v2 resource-limits editor. The desktop
//! mounts the editable inputs; the terminal reads the same typed status,
//! drafts and action affordances as plain body lines (ADR-066).

use crate::bridge::resource_limits::ResourceLimitsView;
use crate::ui::resource_limits::cell_lines;

use super::Frame;

impl Frame {
    pub(super) fn resource_limits(&mut self, view: &ResourceLimitsView, offset: usize) {
        let lines = cell_lines(view).join("\n");
        self.document(&lines, offset);
    }
}
