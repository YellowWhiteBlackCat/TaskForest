//! The NSH workspace has one body owner on both hosts. A pending
//! confirmation is exclusive, then an inspection panel, then the page.
//! Window/cell decoration is not an authority on that priority.

use nsh_core::prelude::*;

use crate::bridge::ViewModel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceScene {
    Confirmation,
    Inspector,
    Page,
}

impl SurfaceScene {
    #[must_use]
    pub fn from_model(model: &ViewModel) -> Self {
        if model.overlay.is_some() {
            Self::Confirmation
        } else if model.has_panel() {
            Self::Inspector
        } else {
            Self::Page
        }
    }
}

/// Host adapters provide content and metrics. Neither may render a second
/// interactive page underneath a confirmation or an active inspector.
pub fn scene_body(
    scene: Memo<SurfaceScene>,
    confirmation: impl Fn() -> AnyElement + 'static,
    inspector: impl Fn() -> AnyElement + Clone + 'static,
    page: impl Fn() -> AnyElement + Clone + 'static,
) -> impl IntoElement {
    when(
        move || scene.get() == SurfaceScene::Confirmation,
        confirmation,
    )
    .otherwise(move || {
        when(
            move || scene.get() == SurfaceScene::Inspector,
            inspector.clone(),
        )
        .otherwise(page.clone())
    })
}
