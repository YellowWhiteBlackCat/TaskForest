//! One frame budget for the desktop shell. The host reports a reactive
//! point-size viewport; NSH spends the shared rail, padding and target
//! decisions once. The body receives only the space left by the chrome.

use nsh_core::{Points, Size};
use taskmanager_theme::tokens::{RowDensity, UiSize};
use taskmanager_ui_contract::FrontendShape;
use taskmanager_ui_contract::presentation::{
    budget::PageLayoutBudget,
    sizes::{ControlRole, ControlState, DensityPoint, UiSizePoint, resolve_size},
    thresholds::bands,
    vocabulary::{BOTTOM_SAFETY_BAND, NavigationPresentation},
};

use taskmanager_nsh_surface::bridge::ViewModel;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub layout: PageLayoutBudget,
    pub size: UiSize,
    pub control: f32,
    pub row: f32,
}

impl Frame {
    pub fn for_window(viewport: Size<Points>, model: &ViewModel) -> Self {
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
        let layout = PageLayoutBudget::for_vertical_frame(
            viewport.width.0,
            viewport.height.0 - control - BOTTOM_SAFETY_BAND,
            &bands(FrontendShape::Nsh),
        );
        Self {
            layout,
            size,
            control,
            row: target(ControlRole::DataRow),
        }
    }

    pub fn labeled(self) -> bool {
        self.layout.navigation == NavigationPresentation::Labeled
    }

    pub fn rail_width(self) -> f32 {
        self.layout.navigation.rail_width() + bands(FrontendShape::Nsh).navigation_horizontal_inset
    }
}
