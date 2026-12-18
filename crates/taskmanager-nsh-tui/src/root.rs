//! Reactive terminal component. The session, projection and text viewport
//! belong to the shared NSH surface; this host owns only screen interaction.

mod chrome;
mod controls;
mod history;
mod menu;
mod navigation;
mod performance;
mod saved_views;
mod special_line;
mod system;

use std::future::Future;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use nsh_core::element::cell_size;
use nsh_core::prelude::*;
use nsh_platform_tui::{App, CellSize, Root};
use taskmanager_application::{AppPage, ProcessDetailsSection};
use taskmanager_assets::product::NSH_APP_ID;
use taskmanager_nsh_surface::bridge::chart_cards::{ChartCursor, ChartRow};
use taskmanager_nsh_surface::bridge::{
    ListRow, PageKind, ProcRow, ProcessRowTarget, ProcessView, Session, SharedSession, SystemRow,
    ViewModel,
};
use taskmanager_nsh_surface::snapshot::{FrameRow, body_rows_at, confirmation_fits};
use taskmanager_nsh_surface::theme_binding::{self, FontBinding};
use taskmanager_nsh_surface::ui::affinity;
use taskmanager_nsh_surface::ui::app_history::{HistoryLayout, app_history};
use taskmanager_nsh_surface::ui::columns::{ColumnPickerLayout, picker};
use taskmanager_nsh_surface::ui::events::{EventLayout, event_center};
use taskmanager_nsh_surface::ui::global::{CopyOutcome, Documents, GlobalLayout, documents};
use taskmanager_nsh_surface::ui::lifecycle::{
    apply_session, bind_appearance, drive_session, mount_session,
};
use taskmanager_nsh_surface::ui::navigation::active_page;
use taskmanager_nsh_surface::ui::performance::gpu_composition::GpuVramRow;
use taskmanager_nsh_surface::ui::performance::directory_usage::{
    directory_usage_rows, DirectoryUsageAction, DirectoryUsageRow,
};
use taskmanager_nsh_surface::ui::performance::replay::ReplayCell;
use taskmanager_nsh_surface::ui::performance::smart::SmartRow;
use taskmanager_nsh_surface::ui::process_properties::insight_controls;
use taskmanager_nsh_surface::ui::process_tree::process_tree_row;
use taskmanager_nsh_surface::ui::scene::{SurfaceScene, scene_body};
use taskmanager_nsh_surface::ui::sidebar_editor::{
    editor as sidebar_editor, SidebarEditorLayout,
};
use taskmanager_nsh_surface::ui::service_inspector::{
    ServiceInspectorRow, ServiceLogLayout, service_log_controls,
};
use taskmanager_nsh_surface::ui::settings::{SettingsLayout, settings};
use taskmanager_nsh_surface::ui::startup_boot::BootRow;
use taskmanager_shell::InventoryRowAnchor;

pub(super) fn app(app_id: Option<String>, demo: bool) -> App {
    App::Rust(
        Root::new::<TerminalRoot>(move || TerminalProps {
            demo: Prop::new(demo),
        })
        .tokens(theme_binding::tokens())
        .capabilities(crate::clipboard::capabilities())
        .app_id(app_id.unwrap_or_else(|| NSH_APP_ID.to_owned())),
    )
}

#[derive(Clone, PartialEq, Props)]
struct TerminalProps {
    demo: Prop<bool>,
}

#[component]
fn TerminalRoot(props: TerminalProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let (session, initial) = mount_session(props.demo.get());
    let model = signal(Rc::new(initial));
    bind_appearance(
        move || model.with(|vm| vm.appearance.clone()),
        FontBinding::HostCells,
    );
    let editing = signal(false);
    let offset = signal(0);
    let chart_cursor = signal(ChartCursor::Live);
    let directory_cursor = signal(None::<String>);
    let grid = computed(move || Grid::measure(&model.get(), editing.get()));
    let frame = computed(move || {
        Frame::plan(
            &model.get(),
            grid.get(),
            offset.get(),
            directory_cursor.get().as_deref(),
        )
    });
    let controls = Controls {
        session: session.clone(),
        owner: Owner::current(),
        model,
        grid,
        frame,
        editing,
        menu: signal(None),
        offset,
        chart_cursor,
        directory_cursor,
    };
    let live = controls.clone();
    drive_session(&session, move |fresh| live.publish(fresh));
    controls.bind();
    let row_height = cell_size().map_or_else(|| CellSize::default().height(), |size| size.height);
    view()
        .flex_1()
        .child(controls.navigation_bindings())
        .child(controls.saved_views_bindings())
        .child(controls.search_character_bindings())
        .child(chrome::tabs(controls.clone(), row_height))
        .child(chrome::search(controls.clone(), row_height))
        .child(chrome::heading(controls.clone(), row_height))
        .child(workspace(controls.clone(), row_height))
        .child(chrome::footer(controls, row_height))
}

fn page(controls: Controls, row_height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let history = controls.clone();
    when(
        move || {
            model.with(|vm| {
                vm.page == PageKind::AppHistory && vm.overlay.is_none() && !vm.has_panel()
            })
        },
        move || {
            let actions = history.clone();
            app_history(
                computed(move || model.with(|vm| vm.history.clone())),
                HistoryLayout {
                    compact: computed(move || grid.get().width < 80),
                    cell_height: Some(row_height),
                },
                move |action| actions.apply(|session| session.history_action(action)),
            )
        },
    )
    .otherwise(move || body(controls.clone(), row_height))
}

/// Resolve the backend's *actual* cell dimensions. Round only at the
/// character boundary, never scale a desktop layout into a terminal.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Grid {
    width: u16,
    body_height: u16,
    tabs: bool,
    search: bool,
    search_input: bool,
    heading: bool,
    footer: bool,
    inspector_header: InspectorHeader,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorHeader {
    None,
    Insights,
    ServiceLog,
}

impl InspectorHeader {
    fn fit(model: &ViewModel, width: u16, rows: u16) -> Self {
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

#[derive(Clone)]
struct Controls {
    session: SharedSession,
    owner: Owner,
    pub(super) model: Signal<Rc<ViewModel>>,
    pub(super) grid: Memo<Grid>,
    frame: Memo<Frame>,
    editing: Signal<bool>,
    menu: Signal<Option<menu::Menu>>,
    offset: Signal<usize>,
    chart_cursor: Signal<ChartCursor>,
    /// Terminal-only focus identity for shared directory actions.
    directory_cursor: Signal<Option<String>>,
}

impl Controls {
    /// A committed effect leaves the menu subtree, but its answer must
    /// live until the root stops. Session revalidates the owner on reply.
    fn task(&self, work: impl Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(work);
        });
    }

    fn apply(&self, change: impl FnOnce(&mut Session)) {
        self.publish(apply_session(&self.session, change));
    }

    fn publish(&self, fresh: ViewModel) {
        let reset_cursor = self.model.with_untracked(|current| {
            current.page != fresh.page
                || current.selected_device != fresh.selected_device
                || current.performance_replay.is_replay()
                    != fresh.performance_replay.is_replay()
                || current.cpu_series.len() > fresh.cpu_series.len()
        }) || matches!(
            self.chart_cursor.get_untracked(),
            ChartCursor::Sample(index) if index >= fresh.cpu_series.len()
        );
        if reset_cursor {
            self.chart_cursor.set(ChartCursor::Live);
        }
        if self
            .menu
            .with_untracked(|menu| menu.as_ref().is_some_and(|m| !m.current(&fresh)))
        {
            self.menu.set(None);
        }
        // Keep the first visible directory action focused when a disk page
        // is entered or a refresh replaces its rows. This mirrors the
        // desktop list owner: arrow keys and Enter always have a stable
        // target instead of leaking into page navigation while the cursor
        // is still None.
        let directory_rows = directory_usage_rows(&fresh);
        let directory_cursor = self.directory_cursor.with_untracked(|cursor| {
            directory_cursor_for_rows(&directory_rows, cursor.as_deref())
        });
        self.directory_cursor.set(directory_cursor);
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

    fn plan(
        model: &ViewModel,
        grid: Grid,
        offset: usize,
        directory_cursor: Option<&str>,
    ) -> Self {
        let (rows, offset) = body_rows_at(model, grid.width, grid.body_height, offset);
        let document_rows = rows.iter().filter(|row| row.document).count();
        let list_rows = rows
            .iter()
            .filter(|row| row.target.is_some() || row.directory.is_some())
            .count();
        let lines = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let FrameRow {
                    text,
                    target,
                    chart,
                    system,
                    replay,
                    boot,
                    service,
                    smart,
                    gpu_vram,
                    directory,
                    ..
                } = row;
                let hit = target
                    .and_then(|at| Hit::at(model, at))
                    .or_else(|| directory.as_ref().map(|row| Hit::Directory(row.key())));
                let selected = hit
                    .as_ref()
                    .is_some_and(|hit| hit.selected(model, directory_cursor));
                Line {
                    index,
                    text,
                    hit,
                    chart,
                    system,
                    replay,
                    boot,
                    service,
                    smart,
                    gpu_vram,
                    directory,
                    selected,
                }
            })
            .collect();
        Self {
            lines,
            offset,
            document_rows,
            list_rows,
            can_confirm: confirmation_fits(model, grid.width, grid.body_height),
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
        _ => &[],
    }
}

/// A key change retires the NSH node, including any pending pointer
/// click. A recycled screen position must not select a different owner.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Hit {
    Process(usize, ProcessRowTarget),
    Device(String),
    List(AppPage, usize, String, Option<InventoryKey>),
    Directory(String),
}

impl Hit {
    fn at(model: &ViewModel, at: usize) -> Option<Self> {
        match model.page {
            PageKind::Applications => Some(Self::Process(at, model.rows.get(at)?.target()?)),
            PageKind::Performance => Some(Self::Device(model.sidebar_devices.get(at)?.key.clone())),
            _ => {
                let row = inventory(model).get(at)?;
                Some(Self::List(
                    active_page(model.page)?,
                    at,
                    row.key.clone(),
                    row.anchor.clone().map(InventoryKey),
                ))
            }
        }
    }

    fn selected(&self, model: &ViewModel, directory_cursor: Option<&str>) -> bool {
        match self {
            Self::Process(at, _) => model.rows.get(*at).is_some_and(|r| r.focused),
            Self::Device(key) => active_device(model) == Some(key.as_str()),
            Self::List(_, at, ..) => model.list_cursor == *at,
            Self::Directory(key) => directory_cursor == Some(key.as_str()),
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
pub(super) struct Line {
    pub(super) index: usize,
    pub(super) text: String,
    pub(super) hit: Option<Hit>,
    pub(super) chart: Option<ChartRow>,
    pub(super) system: Option<SystemRow>,
    pub(super) replay: Option<ReplayCell>,
    pub(super) boot: Option<BootRow>,
    pub(super) service: Option<ServiceInspectorRow>,
    pub(super) smart: Option<SmartRow>,
    pub(super) gpu_vram: Option<GpuVramRow>,
    pub(super) directory: Option<DirectoryUsageRow>,
    pub(super) selected: bool,
}

fn workspace(controls: Controls, row_height: Points) -> impl IntoElement {
    let model = controls.model;
    let confirm = controls.clone();
    let inspector = controls.clone();
    view().flex_1().child(scene_body(
        computed(move || model.with(|vm| SurfaceScene::from_model(vm))),
        move || chrome::confirmation(confirm.clone(), row_height).into_element(),
        move || panel_or_body(inspector.clone(), row_height).into_element(),
        move || page(controls.clone(), row_height).into_element(),
    ))
}

/// Editors retain the backend's real focus, caret and scroll owner. Neither
/// host carries a translated table of preferences or CPU-mask controls.
fn panel_or_body(controls: Controls, row_height: Points) -> impl IntoElement {
    let global = controls.clone();
    let model = controls.model;
    when(
        move || model.with(|vm| vm.global_panel().is_some()),
        move || global_document(global.clone(), row_height),
    )
    .otherwise(move || {
        let saved = controls.clone();
        let fallback = controls.clone();
        when(
            move || model.with(|vm| vm.saved_views.is_some()),
            move || saved_views::inspector(saved.clone(), row_height),
        )
        .otherwise(move || optional_inspectors(fallback.clone(), row_height))
    })
}

fn optional_inspectors(controls: Controls, row_height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let events = controls.clone();
    when(
        move || model.with(|vm| vm.event_center.is_some()),
        move || {
            let actions = events.clone();
            event_center(
                computed(move || model.with(|vm| vm.event_center.clone())),
                EventLayout::Cells {
                    columns: computed(move || grid.get().width),
                    height: row_height,
                },
                move |intent| actions.apply(|session| session.event_center_action(intent)),
            )
        },
    )
    .otherwise(move || {
        let columns = controls.clone();
        let fallback = controls.clone();
        when(
            move || model.with(|vm| vm.column_toggles.is_some()),
            move || {
                let actions = columns.clone();
                scroll().min_h_0().flex_1().child(picker(
                    computed(move || model.with(|vm| vm.column_toggles.clone())),
                    ColumnPickerLayout::Cells { height: row_height },
                    move |intent| actions.apply(|session| session.column_picker_action(intent)),
                ))
            },
        )
        .otherwise(move || editor_or_body(fallback.clone(), row_height))
    })
}

fn global_document(controls: Controls, row_height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let actions = controls.clone();
    documents(
        Documents {
            panel: computed(move || model.with(|vm| vm.global_panel())),
            run: computed(move || model.with(|vm| vm.run_task_availability)),
            repository: computed(|| false),
        },
        GlobalLayout::Cells {
            columns: computed(move || grid.get().width),
            height: row_height,
        },
        move |action| actions.global_choice(action),
        move |text, answer| {
            controls.task(async move {
                let outcome = if crate::clipboard::request(text).await {
                    CopyOutcome::Requested
                } else {
                    CopyOutcome::Failed
                };
                let _ = answer.try_set(Some(outcome));
            });
        },
    )
}

fn editor_or_body(controls: Controls, row_height: Points) -> impl IntoElement {
    let model = controls.model;
    let grid = controls.grid;
    let preferences = controls.clone();
    let sidebar = controls.clone();
    let cpus = controls.clone();
    when(
        move || model.with(|vm| vm.settings.is_some() && vm.sidebar_edit),
        move || {
            let controls = sidebar.clone();
            scroll().min_h_0().flex_1().child(sidebar_editor(
                computed(move || model.with(|vm| vm.sidebar_devices.clone())),
                SidebarEditorLayout::Cells { height: row_height },
                move |action| controls.sidebar_editor_action(action),
            ))
        },
    )
    .otherwise(move || {
        let controls = preferences.clone();
        when(
            move || model.with(|vm| vm.settings.is_some()),
            move || {
                scroll().min_h_0().flex_1().child(settings(
                    computed(move || model.with(|vm| vm.settings.clone())),
                    SettingsLayout::Cells {
                        columns: computed(move || grid.get().width),
                        height: row_height,
                    },
                    move |action| controls.apply(|session| action.apply(session)),
                ))
            },
        )
        .otherwise(move || {
            let cpus = cpus.clone();
            let controls = controls.clone();
            when(
                move || model.with(|vm| vm.affinity.is_some()),
                move || {
                    let controls = cpus.clone();
                    scroll().min_h_0().flex_1().child(affinity::editor(
                        computed(move || model.with(|vm| vm.affinity.clone())),
                        Some(row_height),
                        move |action| controls.apply(|session| session.affinity_action(action)),
                        |_| {},
                    ))
                },
            )
            .otherwise(move || inspector_body(controls.clone(), row_height))
        })
    })
}

fn inspector_body(controls: Controls, row_height: Points) -> impl IntoElement {
    let grid = controls.grid;
    let model = controls.model;
    let input = controls.clone();
    let log = controls.clone();
    view()
        .min_h_0()
        .flex_1()
        .child(when(
            move || grid.get().inspector_header == InspectorHeader::Insights,
            move || {
                let actions = input.clone();
                view().h(row_height).flex_shrink_0().child(insight_controls(
                    computed(move || model.with(|vm| vm.properties.clone())),
                    Some(row_height),
                    move |lease, action| actions.properties_choice(lease, action),
                ))
            },
        ))
        .child(when(
            move || grid.get().inspector_header == InspectorHeader::ServiceLog,
            move || {
                let actions = log.clone();
                view()
                    .h(row_height)
                    .flex_shrink_0()
                    .child(service_log_controls(
                        computed(move || model.with(|vm| vm.service_details.clone())),
                        ServiceLogLayout::Cells {
                            available_columns: Rc::new(move || grid.get().width.into()),
                            row_height,
                        },
                        move |lease, action| actions.service_log_choice(lease, action),
                    ))
            },
        ))
        .child(body(controls, row_height))
}

fn body(controls: Controls, row_height: Points) -> impl IntoElement {
    let frame = controls.frame;
    let model = controls.model;
    view()
        .min_h_0()
        .flex_1()
        .role(move || {
            model.with(|vm| {
                if vm.page == PageKind::Applications && vm.process_view == ProcessView::Tree {
                    AccessibilityRole::Tree
                } else {
                    AccessibilityRole::List
                }
            })
        })
        .child(each(
            move || frame.with(|f| f.lines.clone()),
            |line: &Line| {
                (
                    line.index,
                    line.hit.clone(),
                    line.chart,
                    line.system.as_ref().map(SystemRow::key),
                    line.replay.as_ref().map(ReplayCell::key),
                    line.boot.as_ref().map(BootRow::key),
                    line.service.as_ref().map(ServiceInspectorRow::key),
                    line.smart.as_ref().map(SmartRow::key),
                    line.gpu_vram.as_ref().map(GpuVramRow::key),
                    line.directory.as_ref().map(DirectoryUsageRow::key),
                )
            },
            move |line: ReadSignal<Line>, _| {
                if let Some(row) = special_line::special_line(&controls, line, row_height) {
                    return row;
                }
                let row = text(move || line.with(|line| line.text.clone()))
                    .h(row_height)
                    .number_of_lines(1);
                let Some(hit) = line.with_untracked(|row| row.hit.clone()) else {
                    return row.into_element();
                };
                let controls = controls.clone();
                if let Hit::Process(at, target) = hit {
                    return process_tree_row(
                        move || model.with(|vm| model_process_row(vm, at, &target)),
                        move |row, pick, open| controls.pick_process(row, pick, open),
                    )
                    .h(row_height)
                    .focusable(false)
                    .child(row)
                    .into_element();
                }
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

fn directory_cursor_for_rows(
    rows: &[DirectoryUsageRow],
    cursor: Option<&str>,
) -> Option<String> {
    cursor
        .filter(|key| rows.iter().any(|row| row.key() == key))
        .map(str::to_owned)
        .or_else(|| rows.first().map(DirectoryUsageRow::key))
}

// Callers may inspect the projected row, but only Session validates it at
// activation; a branch is not authority to act on an OS process.
fn model_process_row(
    model: &ViewModel,
    index: usize,
    target: &ProcessRowTarget,
) -> Option<ProcRow> {
    model
        .rows
        .get(index)
        .filter(|row| row.target().as_ref() == Some(target))
        .cloned()
}


#[cfg(test)]
mod directory_cursor_tests {
    use super::*;

    fn rows() -> Vec<DirectoryUsageRow> {
        vec![
            DirectoryUsageRow::Scan {
                root: "/".to_owned(),
            },
            DirectoryUsageRow::Cancel,
            DirectoryUsageRow::Drill {
                label: "var/log".to_owned(),
                root: "/var/log".to_owned(),
            },
        ]
    }

    #[test]
    fn first_directory_action_is_focused_when_cursor_is_unset() {
        let rows = rows();
        assert_eq!(
            directory_cursor_for_rows(&rows, None).as_deref(),
            Some("directory-scan:/")
        );
    }

    #[test]
    fn refresh_keeps_valid_focus_and_stale_focus_returns_to_first() {
        let rows = rows();
        assert_eq!(
            directory_cursor_for_rows(&rows, Some("directory-drill:/var/log")).as_deref(),
            Some("directory-drill:/var/log")
        );
        assert_eq!(
            directory_cursor_for_rows(&rows, Some("missing")).as_deref(),
            Some("directory-scan:/")
        );
    }
}
