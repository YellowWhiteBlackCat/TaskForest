//! The cell grid the terminal host composes into.
//!
//! The grid is the host's own layout measurement: it knows how many
//! character cells the backend really has and which bands the page may
//! spend on them.

use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use nsh_platform_tui::CellSize;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::ui::scene::SurfaceScene;

/// Resolve the backend's *actual* cell dimensions. Round only at the
/// character boundary, never scale a desktop layout into a terminal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(in crate::root) width: u16,
    pub(in crate::root) body_height: u16,
    pub(in crate::root) tabs: bool,
    pub(in crate::root) search: bool,
    pub(in crate::root) search_input: bool,
    pub(in crate::root) heading: bool,
    pub(in crate::root) footer: bool,
    pub(in crate::root) inspector_header: InspectorHeader,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::root) enum InspectorHeader {
    None,
    Insights,
    ServiceLog,
}

impl InspectorHeader {
    pub(in crate::root) fn fit(model: &ViewModel, width: u16, rows: u16) -> Self {
        if model.overlay.is_some() || width < 16 || rows < 3 {
            Self::None
        } else if model
            .properties
            .as_ref()
            .is_some_and(|doc| doc.section_selected == ProcessDetailsSection::Insights)
        {
            Self::Insights
        } else if model
            .service_details
            .as_ref()
            .is_some_and(|doc| !doc.logs.controls.is_empty())
        {
            Self::ServiceLog
        } else {
            Self::None
        }
    }
}

impl Grid {
    pub(in crate::root) fn measure(model: &ViewModel, editing: bool) -> Self {
        let viewport = window();
        let fallback = CellSize::default();
        let (w, h) = cell_size().map_or((fallback.width(), fallback.height()), |cell| {
            (cell.width, cell.height)
        });
        // AppView obtains these dimensions from a Ratatui Rect (u16),
        // multiplied by the same finite, positive cell size.
        let width = (viewport.width.0 / w.0).round() as u16;
        let height = (viewport.height.0 / h.0).round() as u16;
        let covered = SurfaceScene::from_model(model) != SurfaceScene::Page;
        let footer = model.overlay.is_none() && height >= 3;
        let search_input = !covered && width > 0 && height >= 2;
        // If a terminal shrinks to one line during editing, leave that
        // line with the focused input. Closing and remounting it here
        // would leave the host's query slot and the shell out of sync.
        let search = !covered
            && width > 0
            && (if editing {
                height > 0
            } else {
                height >= 2 && !model.search_query.is_empty()
            });
        let heading = !covered && height >= 2 + u16::from(search) + u16::from(footer);
        let tabs = !covered && height >= 5 + u16::from(search) && width >= 20;
        let body_height =
            height - u16::from(tabs) - u16::from(search) - u16::from(heading) - u16::from(footer);
        let inspector_header = InspectorHeader::fit(model, width, body_height);
        Self {
            width,
            body_height: body_height - u16::from(inspector_header != InspectorHeader::None),
            tabs,
            search,
            search_input,
            heading,
            footer,
            inspector_header,
        }
    }
}
