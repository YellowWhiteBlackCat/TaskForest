//! One navigation component: canonical route nodes, actions and accessibility
//! in both products. Point hosts provide measured geometry and icon affordances;
//! the terminal grades the same routes down to whole-cell shortcut labels.

use std::rc::Rc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_application::AppPage;
use taskmanager_icons::asset_bytes;
use taskmanager_shell::{PageHelp, page_help};
use taskmanager_theme::tokens::{FONT_WEIGHT_BOLD, SPACE_4, SPACE_6, SPACE_8};
use taskmanager_ui_contract::IconId;
use taskmanager_ui_contract::navigation::NavOrientation;
use taskmanager_ui_contract::presentation::vocabulary::BOTTOM_SAFETY_BAND;
use unicode_width::UnicodeWidthStr;

use super::ChromeMetrics;
use crate::bridge::PageKind;
use crate::theme_binding::panel_radius;

/// Semantic page identity shared by the header, tab strip and shortcut adapters.
#[must_use]
pub const fn active_page(page: PageKind) -> Option<AppPage> {
    Some(match page {
        PageKind::Applications => AppPage::Applications,
        PageKind::Performance => AppPage::Performance,
        PageKind::System => AppPage::System,
        PageKind::Services => AppPage::Services,
        PageKind::Startup => AppPage::Startup,
        PageKind::Users => AppPage::Users,
        PageKind::AppHistory => AppPage::AppHistory,
        PageKind::Other => return None,
    })
}

/// The owner label shared with the traditional TaskForest tab strip.
#[must_use]
pub fn caption(page: PageKind) -> &'static str {
    active_page(page)
        .and_then(|id| page_help().into_iter().find(|entry| entry.page == id))
        .map_or("", |entry| entry.label)
}

/// Geometry at the NSH platform boundary, not a second page definition.
#[derive(Clone, Copy)]
pub enum NavigationLayout {
    Points {
        metrics: Memo<ChromeMetrics>,
        orientation: NavOrientation,
    },
    Cells {
        columns: Memo<u16>,
        height: Points,
    },
}

/// Shared navigation element. Trailing controls remain fixed outside the
/// horizontal desktop scroll owner; the cell adapter needs none.
pub fn navigation(
    layout: NavigationLayout,
    active: Memo<Option<AppPage>>,
    select: impl Fn(AppPage) + 'static,
    trailing: impl IntoElements,
) -> impl IntoElement {
    let pages = page_help();
    let on_select = Rc::new(select);
    let full_cells = "Alt+".width()
        + pages
            .iter()
            .map(|page| page.label.width() + 4)
            .sum::<usize>();
    let mut items = view().role(AccessibilityRole::Tablist).min_w_0();
    items = match layout {
        NavigationLayout::Points {
            orientation: NavOrientation::Vertical,
            ..
        } => items.flex_col().gap(px(SPACE_4.0)),
        NavigationLayout::Points { .. } => {
            items.flex_row().items_center().w_full().gap(px(SPACE_4.0))
        }
        NavigationLayout::Cells { height, .. } => items
            .flex_row()
            .h(height)
            .child(text("Alt+").number_of_lines(1)),
    };
    for page in pages {
        let selected = move || active.get() == Some(page.page);
        let action = on_select.clone();
        let tab = button()
            .role(Some(AccessibilityRole::Tab))
            .test_id(page.command.label_key())
            .accessibility_label(Some(SharedString::from(page.label)))
            .accessibility_hint(Some(SharedString::from(page.description)))
            .selected(selected)
            .on_press(move || action(page.page));

        let tab = match layout {
            NavigationLayout::Points {
                metrics,
                orientation,
            } => {
                let tooltip = format!("{}  {}", page.label, page.shortcut);
                let tab = point_control(tab, metrics, page.label, tooltip, page.icon, selected)
                    .style_when(selected, |s| {
                        s.font_weight(FontWeight(FONT_WEIGHT_BOLD.0 as u16))
                    });
                if orientation == NavOrientation::Horizontal {
                    tab.flex_1().justify_center()
                } else {
                    tab.flex_shrink_0().w_full()
                }
            }
            NavigationLayout::Cells { columns, height } => {
                tab.h(height).focusable(false).flex_shrink_0().child(
                    text(move || tab_label(page, selected(), columns.get().into(), full_cells))
                        .number_of_lines(1),
                )
            }
        };
        items = items.child(tab);
    }

    let base = view().test_id("nsh-navigation").flex_shrink_0().min_w_0();
    match layout {
        NavigationLayout::Cells { height, .. } => base.h(height).child(items),
        NavigationLayout::Points {
            metrics,
            orientation,
        } => {
            let point_chrome = base
                .bg(move || theme().card)
                .rounded(panel_radius)
                .border_1()
                .border_color(move || theme().border)
                .gap(px(SPACE_6.0));
            if orientation == NavOrientation::Horizontal {
                point_chrome
                    .flex_row()
                    .items_center()
                    .my(px(SPACE_6.0))
                    .mx(px(SPACE_8.0))
                    .px(px(SPACE_4.0))
                    .child(
                        scroll()
                            .horizontal()
                            .flex_1()
                            .min_w_0()
                            .h(move || metrics.get().control)
                            .child(items.min_w(move || {
                                let gaps = pages.len().saturating_sub(1) as f32 * SPACE_4.0;
                                px(metrics.get().control.0 * pages.len() as f32 + gaps)
                            })),
                    )
                    .children(trailing.into_elements())
            } else {
                point_chrome
                    .flex_col()
                    .min_h_0()
                    .px(px(SPACE_4.0))
                    .pb(px(BOTTOM_SAFETY_BAND))
                    .w(move || metrics.get().rail_width)
                    .child(scroll().flex_1().min_h_0().child(items))
                    .children(trailing.into_elements())
            }
        }
    }
}

fn tab_label(page: PageHelp, selected: bool, width: usize, full: usize) -> String {
    let number = page.shortcut.strip_prefix("Alt+").unwrap_or(page.shortcut);
    // The cell host budgets space for every route before admitting labels.
    let all = width >= full;
    let label = all || (selected && width >= 20 + page.label.width());
    let content = if label {
        format!("{number} {}", page.label)
    } else {
        number.to_owned()
    };
    if selected {
        format!("[{content}]")
    } else if all {
        format!(" {content} ")
    } else {
        format!(" {content}")
    }
}

/// Icon-bearing desktop tool that shares the navigation control's hit
/// target, type, palette and focus feedback. Labels are owner-localized.
pub fn icon_control(
    metrics: Memo<ChromeMetrics>,
    id: &'static str,
    label: &'static str,
    icon: IconId,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> ButtonElement {
    point_control(
        button()
            .test_id(id)
            .accessibility_label(Some(SharedString::from(label)))
            .selected(selected)
            .on_press(press),
        metrics,
        label,
        label.to_owned(),
        icon,
        selected,
    )
}

fn point_control(
    button: ButtonElement,
    metrics: Memo<ChromeMetrics>,
    label: &'static str,
    tooltip: String,
    icon: IconId,
    selected: impl Fn() -> bool + Copy + 'static,
) -> ButtonElement {
    let markup = asset_bytes(icon).and_then(|bytes| std::str::from_utf8(bytes).ok());
    let mut button = button
        .tooltip(
            text(tooltip)
                .p(px(SPACE_8.0))
                .rounded(move || theme().radius)
                .bg(move || theme().card)
                .text_color(move || theme().card_foreground),
        )
        .min_h(move || metrics.get().control)
        .min_w(move || metrics.get().control)
        .flex_row()
        .gap(px(SPACE_4.0))
        .px(px(SPACE_4.0))
        .items_center()
        .style_when(move || !metrics.get().labeled, |s| s.justify_center())
        .rounded(move || theme().radius)
        .bg(move || {
            if selected() {
                theme().secondary
            } else {
                theme().card
            }
        })
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring));
    if let Some(markup) = markup {
        button = button.child(
            image(ImageSrc::svg_markup(markup))
                .size(move || metrics.get().icon)
                .flex_shrink_0()
                .tint_color(move || {
                    if selected() {
                        theme().primary
                    } else {
                        theme().foreground
                    }
                }),
        );
    }
    button.child(when(
        move || metrics.get().labeled || markup.is_none(),
        move || {
            text(label)
                .min_w_0()
                .flex_shrink(1.0)
                .truncate()
                .text_color(move || theme().foreground)
        },
    ))
}
