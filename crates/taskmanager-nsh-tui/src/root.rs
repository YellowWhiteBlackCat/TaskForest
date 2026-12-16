//! Reactive terminal component. The session, projection and text viewport
//! belong to the shared NSH surface; this host owns only screen interaction.

mod chrome;
mod controls;
mod menu;

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use nsh_platform_tui::{App, CellSize, Root};
use taskmanager_application::AppPage;
use taskmanager_assets::product::NSH_APP_ID;
use taskmanager_nsh_surface::bridge::{
    ListRow, PageKind, Session, SharedSession, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::snapshot::{FrameRow, confirmation_fits, frame_rows_at};
use taskmanager_nsh_surface::theme_binding;
use taskmanager_shell::{InventoryRowAnchor, ProcessRowAnchor};

pub(super) fn app(app_id: Option<String>, demo: bool) -> App {
    App::Rust(
        Root::new::<TerminalRoot>(move || TerminalProps {
            demo: Prop::new(demo),
        })
        .tokens(theme_binding::tokens())
        .app_id(app_id.unwrap_or_else(|| NSH_APP_ID.to_owned())),
    )
}

#[derive(Clone, PartialEq, Props)]
struct TerminalProps {
    demo: Prop<bool>,
}

#[component]
fn TerminalRoot(props: TerminalProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let session = if props.demo.get() {
        Session::demo()
    } else {
        Session::live_or_failed()
    };
    let live = session.live_enabled();
    let model = signal(Rc::new(session.view_model()));
    let editing = signal(false);
    let offset = signal(0);
    let grid = computed(move || Grid::measure(&model.get(), editing.get()));
    let frame = computed(move || Frame::plan(&model.get(), grid.get(), offset.get()));
    let controls = Controls {
        session: Rc::new(RefCell::new(session)),
        model,
        grid,
        frame,
        editing,
        menu: signal(None),
        offset,
    };
    if live {
        let live = controls.clone();
        set_interval(Duration::from_secs(1), move || live.apply(Session::drain));
    }
    controls.bind();
    let row_height = cell_size().map_or_else(|| CellSize::default().height(), |size| size.height);
    view()
        .flex_1()
        .child(chrome::tabs(controls.clone(), row_height))
        .child(chrome::search(controls.clone(), row_height))
        .child(body(controls.clone(), row_height))
        .child(chrome::footer(controls, row_height))
}

/// Resolve the backend's *actual* cell dimensions. Round only at the
/// character boundary, never scale a desktop layout into a terminal.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Grid {
    width: u16,
    body_height: u16,
    tabs: bool,
    search: bool,
    footer: bool,
}

impl Grid {
    fn measure(model: &ViewModel, editing: bool) -> Self {
        let viewport = window();
        let fallback = CellSize::default();
        let (w, h) = cell_size().map_or((fallback.width(), fallback.height()), |cell| {
            (cell.width, cell.height)
        });
        // AppView obtains these dimensions from a Ratatui Rect (u16),
        // multiplied by the same finite, positive cell size.
        let width = (viewport.width.0 / w.0).round() as u16;
        let height = (viewport.height.0 / h.0).round() as u16;
        let covered = model.overlay.is_some() || model.has_panel();
        let footer = height >= 3;
        let search = !covered && height >= 2 && (editing || !model.search_query.is_empty());
        let tabs = !covered && height >= 5 + u16::from(search) && width >= 20;
        Self {
            width,
            body_height: height - u16::from(tabs) - u16::from(search) - u16::from(footer),
            tabs,
            search,
            footer,
        }
    }
}

#[derive(Clone)]
struct Controls {
    session: SharedSession,
    model: Signal<Rc<ViewModel>>,
    grid: Memo<Grid>,
    frame: Memo<Frame>,
    editing: Signal<bool>,
    menu: Signal<Option<menu::Menu>>,
    offset: Signal<usize>,
}

impl Controls {
    fn apply(&self, change: impl FnOnce(&mut Session)) {
        let fresh = {
            let mut session = borrow_session(&self.session);
            change(&mut session);
            session.view_model()
        };
        if self
            .menu
            .with_untracked(|menu| menu.as_ref().is_some_and(|m| !m.current(&fresh)))
        {
            self.menu.set(None);
        }
        self.model.set(Rc::new(fresh));
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Frame {
    lines: Vec<Line>,
    offset: usize,
    document_rows: usize,
    list_rows: usize,
    can_confirm: bool,
}

impl Frame {
    fn focused(&self) -> bool {
        self.lines.iter().any(|line| line.selected)
    }

    fn plan(model: &ViewModel, grid: Grid, offset: usize) -> Self {
        let (rows, offset) = frame_rows_at(model, grid.width, grid.body_height, offset);
        let document_rows = rows.iter().filter(|row| row.document).count();
        let list_rows = rows.iter().filter(|row| row.target.is_some()).count();
        let lines = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let FrameRow { text, target, .. } = row;
                let hit = target.and_then(|at| Hit::at(model, at));
                let selected = hit.as_ref().is_some_and(|hit| hit.selected(model));
                Line {
                    index,
                    text,
                    hit,
                    selected,
                }
            })
            .collect();
        Self {
            lines,
            offset,
            document_rows,
            list_rows,
            can_confirm: grid.footer && confirmation_fits(model, grid.width, grid.body_height),
        }
    }
}

/// Inventory anchors carry sort metadata, compared by Eq even though
/// the hash only needs the immutable identity and revision.
#[derive(Clone, PartialEq, Eq)]
struct InventoryKey(InventoryRowAnchor);

impl Hash for InventoryKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.id().hash(state);
        self.0.generation().revision().hash(state);
    }
}

fn inventory(model: &ViewModel) -> &[ListRow] {
    match model.page {
        PageKind::Services => &model.services,
        PageKind::Startup => &model.startup,
        PageKind::Users => &model.sessions,
        PageKind::AppHistory => &model.history_rows,
        _ => &[],
    }
}

/// A key change retires the NSH node, including any pending pointer
/// click. A recycled screen position must not select a different owner.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Hit {
    Process(usize, ProcessRowAnchor),
    Device(String),
    List(AppPage, usize, String, Option<InventoryKey>),
}

impl Hit {
    fn at(model: &ViewModel, at: usize) -> Option<Self> {
        match model.page {
            PageKind::Applications => Some(Self::Process(at, model.rows.get(at)?.anchor?)),
            PageKind::Performance => Some(Self::Device(model.sidebar_devices.get(at)?.key.clone())),
            _ => {
                let row = inventory(model).get(at)?;
                Some(Self::List(
                    controls::page_for(model.page)?,
                    at,
                    row.key.clone(),
                    row.anchor.clone().map(InventoryKey),
                ))
            }
        }
    }

    fn selected(&self, model: &ViewModel) -> bool {
        match self {
            Self::Process(at, _) => model.rows.get(*at).is_some_and(|r| r.focused),
            Self::Device(key) => active_device(model) == Some(key.as_str()),
            Self::List(_, at, ..) => model.list_cursor == *at,
        }
    }
}

fn active_device(model: &ViewModel) -> Option<&str> {
    model
        .selected_device
        .as_deref()
        .or_else(|| model.perf_detail.as_ref().map(|d| d.key.as_str()))
}

#[derive(Clone, PartialEq, Eq)]
struct Line {
    index: usize,
    text: String,
    hit: Option<Hit>,
    selected: bool,
}

fn body(controls: Controls, row_height: Points) -> impl IntoElement {
    let frame = controls.frame;
    view().flex_1().role(AccessibilityRole::List).child(each(
        move || frame.with(|f| f.lines.clone()),
        |line: &Line| (line.index, line.hit.clone()),
        move |line: ReadSignal<Line>, _| {
            let row = text(move || line.with(|line| line.text.clone()))
                .h(row_height)
                .number_of_lines(1);
            let Some(hit) = line.with_untracked(|row| row.hit.clone()) else {
                return row.into_element();
            };
            let controls = controls.clone();
            view()
                .h(row_height)
                .role(AccessibilityRole::Option)
                .focusable(false)
                .accessibility_state(move || AccessibilityState {
                    selected: line.with(|line| line.selected),
                    ..AccessibilityState::default()
                })
                .on_press(move |event: &PressEvent| controls.pick(&hit, event))
                .child(row)
                .into_element()
        },
    ))
}
