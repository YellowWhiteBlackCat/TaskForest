//! The NSH root component: shared-shell pages bound to live projections.
//!
//! The component owns one [`Session`] (shared shell + app-host client).
//! A one-second tick task performs the bounded non-blocking drain on the
//! engine thread and republishes the projection into a signal; page
//! buttons submit shell actions through the same session. Demo mode
//! binds the shell fixture and performs no host I/O.

use std::sync::{Arc, OnceLock};

use nsh_base::theme;
use nsh_core::FontSmoothing;
use nsh_core::LineHeight;
use nsh_core::element::KeyEvent;
use nsh_core::geometry::{Length, px};
use nsh_core::prelude::*;
use taskforest_core::core::config::TEXT_RENDERING_GRAYSCALE;
use taskmanager_application::i18n::t;
use taskmanager_ui_contract::navigation::NavOrientation;

mod bars;
mod charts;
mod chrome;
mod content;
mod frame;
mod hardware_cards;
mod keyboard;
mod page_text;
mod rows;
mod run_bars;
mod settings_bar;
mod sidebar;
mod sort_header;
mod table;

use bars::{
    about_app_bar, about_bar, alert_events_bar, alert_rules_bar, alerts_bar, columns_bar,
    containers_bar, health_bar, help_bar, properties_bar, saved_views_bar, service_details_bar,
    smart_details_bar,
};
use frame::Frame;
use run_bars::{affinity_bar, diagnostic_bar, first_run_bar, run_task_bar};
use settings_bar::settings_bar;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcRow, ProcessActionMenu, Session, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::theme_binding::FontBinding;
use taskmanager_nsh_surface::ui::lifecycle::{
    apply_session, bind_appearance, drive_session, mount_session,
};

static DEMO_MODE: OnceLock<bool> = OnceLock::new();

/// Record the harness demo flag before the engine starts (one root app
/// per process, set once from `run_gui`).
pub fn set_demo(demo: bool) {
    let _ = DEMO_MODE.set(demo);
}

fn demo_mode() -> bool {
    DEMO_MODE.get().copied().unwrap_or(false)
}

/// Bind the persisted text-rendering token to the NSH font-smoothing
/// style: grayscale requests antialiased glyphs, the platform default
/// and subpixel keep the platform's own rendering (`Auto`).
fn smoothing_for(token: &str) -> FontSmoothing {
    if token == TEXT_RENDERING_GRAYSCALE {
        FontSmoothing::Antialiased
    } else {
        FontSmoothing::Auto
    }
}

/// Republish the session projection into the model and row signals.
pub(super) fn publish(
    session: &SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) {
    set_projection(apply_session(session, |_| {}), model, rows, search);
}

fn set_projection(
    fresh: ViewModel,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) {
    batch(|| {
        rows.set(if fresh.page == PageKind::Applications {
            fresh.rows.clone()
        } else {
            Vec::new()
        });
        search.set(fresh.search_query.clone());
        model.set(fresh);
    });
}

/// Root surface of the NSH product.
#[component]
pub fn TaskForestRoot() -> impl IntoElement {
    let (session, initial) = mount_session(demo_mode());
    let smoothing = smoothing_for(&initial.text_rendering);
    let rows = signal(if initial.page == PageKind::Applications {
        initial.rows.clone()
    } else {
        Vec::new()
    });
    let search = signal(initial.search_query.clone());
    let model = signal(initial);
    bind_appearance(
        move || model.with(|vm| vm.appearance.clone()),
        FontBinding::Configured,
    );
    drive_session(&session, move |fresh| {
        set_projection(fresh, model, rows, search)
    });
    let nav_orientation = signal(NavOrientation::default());
    let ui = ShellUi {
        session,
        model,
        rows,
        search,
        search_field: element_ref(),
        editing: signal(false),
        composing: signal(false),
        page: computed(move || model.with(|vm| vm.page)),
        nav_orientation,
        frame: computed(move || {
            let viewport = window();
            model.with(|vm| Frame::for_window(viewport, vm, nav_orientation.get()))
        }),
        tools: signal(false),
        expanded: signal(false),
        process_menu_lease: signal(None),
    };
    provide_context(ui.frame);
    provide_context(CompositionState(ui.composing));
    ui.bind_shortcuts();
    let key_ui = ui.clone();
    let panel_ui = ui.clone();
    let workspace_ui = ui.clone();
    let confirm_ui = ui.clone();
    // Windows are independent of the active page. Do not destroy a detached
    // chart just because a dialog temporarily occupies the content slot.
    view()
        .test_id("nsh-root")
        .flex_1()
        .min_w_0()
        .min_h_0()
        .bg(move || theme().background)
        .font_smoothing(smoothing)
        .text_size(move || Length::from(px(model.with(|vm| vm.ui_font_size))))
        .line_height(move || LineHeight::Multiple(model.with(|vm| vm.density_line_height)))
        .focusable(true)
        .on_key_down(move |event: &KeyEvent| key_ui.key_down(event))
        .child(
            when(
                move || model.with(|vm| vm.overlay.is_some()),
                move || confirm_ui.confirmation(),
            )
            .otherwise(move || {
                let panel = panel_ui.clone();
                let workspace = workspace_ui.clone();
                when(
                    move || model.with(ViewModel::has_panel),
                    move || panel.panel(),
                )
                .otherwise(move || workspace.workspace())
            }),
        )
        .child(ui.bind(charts::chart_window))
}

/// Only renderer state lives here. The model is the authoritative selection,
/// owner of the query and sole source of visibility for gated surfaces.
#[derive(Clone)]
struct ShellUi {
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    search_field: ElementRef,
    editing: Signal<bool>,
    composing: Signal<bool>,
    page: Memo<PageKind>,
    nav_orientation: Signal<NavOrientation>,
    frame: Memo<Frame>,
    tools: Signal<bool>,
    expanded: Signal<bool>,
    process_menu_lease: Signal<Option<Arc<ProcessActionMenu>>>,
}

#[derive(Clone, Copy)]
struct CompositionState(Signal<bool>);

/// NSH Base supplies keyboard and accessibility semantics, but leaves all
/// sizing and focus feedback to the host. Use the same target in every bar.
fn action_button() -> nsh_base::ButtonElement {
    let button = nsh_base::button()
        .min_w_0()
        .px_2()
        .justify_center()
        .rounded(move || theme().radius)
        .bg(move || theme().background)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring));
    if let Some(frame) = use_context::<Memo<Frame>>() {
        button.min_h(move || px(frame.get().control))
    } else {
        button
    }
}

impl ShellUi {
    fn bind<E: IntoElement>(
        &self,
        build: impl FnOnce(SharedSession, Signal<ViewModel>, Signal<Vec<ProcRow>>, Signal<String>) -> E,
    ) -> E {
        build(self.session.clone(), self.model, self.rows, self.search)
    }

    fn dispatch(&self, action: impl FnOnce(&mut Session)) {
        let old_page = self.page.get_untracked();
        set_projection(
            apply_session(&self.session, action),
            self.model,
            self.rows,
            self.search,
        );
        if self.page.get_untracked() != old_page {
            self.reset_transients();
        }
    }

    fn reset_transients(&self) {
        if self.editing.get_untracked() {
            self.search_field.blur();
            borrow_session(&self.session).finish_search();
            self.editing.set(false);
        }
        self.composing.set(false);
        self.expanded.set(false);
        self.process_menu_lease.set(None);
        self.tools.set(false);
    }

    /// One bounded inspection surface, never another flex sibling below
    /// the live table. The close control stays fixed even for long logs.
    fn panel(&self) -> impl IntoElement + use<> {
        let frame = self.frame;
        let close = self.clone();
        view()
            .test_id("nsh-panel")
            .flex_1()
            .min_h_0()
            .p(move || px(frame.get().layout.page_padding))
            .child(
                view().flex_row().justify_end().child(
                    nsh_base::button()
                        .test_id("nsh-panel-close")
                        .min_h(move || px(frame.get().control))
                        .px_3()
                        .justify_center()
                        .rounded(move || theme().radius)
                        .bg(move || theme().secondary)
                        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
                        .on_press(move || close.dispatch(Session::dismiss_panel))
                        .child(text(t("common.close")).text_color(move || theme().foreground)),
                ),
            )
            .child(
                scroll()
                    .test_id("nsh-inspector")
                    .min_h_0()
                    .flex_1()
                    .bg(move || theme().card)
                    .child(
                        view()
                            .gap_2()
                            .p(move || px(frame.get().layout.page_padding))
                            .child(self.bind(about_bar))
                            .child(self.bind(about_app_bar))
                            .child(self.bind(help_bar))
                            .child(self.bind(diagnostic_bar))
                            .child(self.bind(first_run_bar))
                            .child(self.bind(run_task_bar))
                            .child(self.bind(affinity_bar))
                            .child(self.bind(service_details_bar))
                            .child(self.bind(settings_bar))
                            .child(self.bind(alerts_bar))
                            .child(self.bind(alert_rules_bar))
                            .child(self.bind(alert_events_bar))
                            .child(self.bind(saved_views_bar))
                            .child(self.bind(properties_bar))
                            .child(self.bind(containers_bar))
                            .child(self.bind(health_bar))
                            .child(self.bind(smart_details_bar))
                            .child(self.bind(columns_bar)),
                    ),
            )
    }
}

#[cfg(test)]
#[path = "../tests/headless/root_layout_tests.rs"]
mod layout_tests;
