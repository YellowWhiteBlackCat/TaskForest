//! The cell grid the terminal host composes into.
//!
//! The grid is the host's own layout measurement: it knows how many
//! character cells the backend really has and which bands the page may
//! spend on them.

use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use nsh_platform_tui::CellSize;
use taskmanager_application::ProcessDetailsSection;
use taskmanager_nsh_surface::bridge::{PageKind, ViewModel};
use taskmanager_nsh_surface::ui::scene::SurfaceScene;

use super::layout::{self, LayoutPreset};

/// Resolve the backend's *actual* cell dimensions. Round only at the
/// character boundary, never scale a desktop layout into a terminal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grid {
    pub(in crate::root) width: u16,
    pub(in crate::root) body_height: u16,
    /// Width of the page body slot after an admitted detail sidebar.
    pub(in crate::root) body_width: u16,
    /// Reserved sidebar columns; zero when no sidebar is painted.
    pub(in crate::root) detail_width: u16,
    pub(in crate::root) tabs: bool,
    pub(in crate::root) search: bool,
    pub(in crate::root) search_input: bool,
    pub(in crate::root) heading: bool,
    pub(in crate::root) footer: bool,
    pub(in crate::root) inspector_header: InspectorHeader,
}

/// The root-owned row between page content and the footer.
///
/// This is part of the frame budget, not a page-local padding tweak. Every
/// page sharing the footer gets the same one-cell separation from it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::root) enum BottomSafetyRow {
    None,
    One,
}

impl BottomSafetyRow {
    fn for_footer(footer: bool) -> Self {
        if footer { Self::One } else { Self::None }
    }

    fn deduct(self, rows: u16) -> u16 {
        rows.saturating_sub(match self {
            Self::None => 0,
            Self::One => 1,
        })
    }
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
    pub(in crate::root) fn measure(
        model: &ViewModel,
        editing: bool,
        layout_preset: LayoutPreset,
    ) -> Self {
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
        let mut heading = !covered && height >= 2 + u16::from(search) + u16::from(footer);
        let tabs = !covered && height >= 5 + u16::from(search) && width >= 20;
        let bottom_safety = BottomSafetyRow::for_footer(footer);
        let mut body_height = height
            .saturating_sub(u16::from(tabs))
            .saturating_sub(u16::from(search))
            .saturating_sub(u16::from(heading))
            .saturating_sub(u16::from(footer));
        body_height = bottom_safety.deduct(body_height);
        // Heading is optional chrome. Preserve a readable content floor after
        // the safety row has been charged, rather than hiding the focused row
        // behind a title that is useful only when the page has spare height.
        const MIN_CONTENT_ROWS: u16 = 5;
        if heading && body_height < MIN_CONTENT_ROWS {
            heading = false;
            body_height = body_height.saturating_add(1);
        }
        if layout_preset.compact_chrome() && heading {
            heading = false;
            body_height = body_height.saturating_add(1);
        }
        let detail_eligible = layout_preset.shows_detail_sidebar()
            && model.page == PageKind::Applications
            && !model.has_panel()
            && model.overlay.is_none();
        let detail_width = if detail_eligible {
            layout::detail_columns(width, body_height)
        } else {
            0
        };
        let body_width = width.saturating_sub(detail_width + u16::from(detail_width > 0));
        let inspector_header = InspectorHeader::fit(model, width, body_height);
        Self {
            width,
            body_height: body_height
                .saturating_sub(u16::from(inspector_header != InspectorHeader::None)),
            body_width,
            detail_width,
            tabs,
            search,
            search_input,
            heading,
            footer,
            inspector_header,
        }
    }
}
