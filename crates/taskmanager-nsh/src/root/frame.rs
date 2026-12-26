//! One frame budget for the desktop shell. The host reports a reactive
//! point-size viewport; NSH spends the shared rail, padding and target
//! decisions once. The body receives only the space left by the chrome.

use nsh_core::geometry::px;
use nsh_core::{Points, Size};
use taskmanager_theme::tokens::{RowDensity, SPACE_6, UiSize};
use taskmanager_ui_contract::FrontendShape;
use taskmanager_ui_contract::navigation::NavOrientation;
use taskmanager_ui_contract::presentation::{
    budget::PageLayoutBudget,
    sizes::{ControlRole, ControlState, DensityPoint, UiSizePoint, resolve_size},
    thresholds::bands,
    vocabulary::{BOTTOM_SAFETY_BAND, NavigationPresentation},
};

use taskmanager_nsh_surface::bridge::ViewModel;
use taskmanager_nsh_surface::ui::ChromeMetrics;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub layout: PageLayoutBudget,
    pub size: UiSize,
    pub control: f32,
    pub row: f32,
    /// Dense process-table row pitch: the table rung's line box plus the
    /// density's padding. Separate from `row` so only the process table
    /// adopts the denser rung instead of every list in the product.
    pub table_row: f32,
}

impl Frame {
    pub fn for_window(
        viewport: Size<Points>,
        model: &ViewModel,
        orientation: NavOrientation,
    ) -> Self {
        // The shared host publishes resolved metrics, not a second config
        // decoder. Lift them back to their owner roles for other rungs.
        let size = UiSize::ALL
            .into_iter()
            .find(|size| size.body_font_size().0 == model.ui_font_size)
            .unwrap_or_default();
        let density = RowDensity::ALL
            .into_iter()
            .find(|density| density.line_height().0 == model.density_line_height)
            .unwrap_or(RowDensity::Comfortable);
        let target = |role| {
            let measurement = resolve_size(
                FrontendShape::Nsh,
                role,
                ControlState::Normal,
                UiSizePoint {
                    control_height: size.control_height().0,
                    body_font_size: size.body_font_size().0,
                    renderer_scale: size.renderer_scale(),
                },
                DensityPoint {
                    row_padding_y: density.row_padding_y().0,
                    line_height: density.line_height().0,
                },
            );
            measurement.hit_target.unwrap_or(measurement.extent)
        };
        let control = target(ControlRole::Tab);
        let bands = bands(FrontendShape::Nsh);
        let page_height = viewport.height.0 - control - BOTTOM_SAFETY_BAND;
        let layout = match orientation {
            NavOrientation::Horizontal => PageLayoutBudget::for_viewport(
                viewport.width.0,
                page_height - control - SPACE_6.0 * 2.0,
                &bands,
            ),
            NavOrientation::Vertical => {
                PageLayoutBudget::for_vertical_frame(viewport.width.0, page_height, &bands)
            }
        };
        Self {
            layout,
            size,
            control,
            row: target(ControlRole::DataRow),
            table_row: size.table_row_height(density).0,
        }
    }

    pub fn chrome(self) -> ChromeMetrics {
        ChromeMetrics::from_size(
            self.size,
            px(self.control),
            px(self.layout.page_padding),
            px(self.layout.navigation.rail_width()
                + bands(FrontendShape::Nsh).navigation_horizontal_inset),
            self.layout.navigation == NavigationPresentation::Labeled,
        )
    }
}
