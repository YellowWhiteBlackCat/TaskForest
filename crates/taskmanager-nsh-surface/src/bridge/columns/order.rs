//! Applications band positions, independent of visibility and measured width.
//! The old terminal picker swaps neighboring movable columns. Keep the shared
//! GPUI column defaults and reserve the existing Name, PID and CPU slots.

use taskmanager_ui_contract::PROCESS_COLUMNS;
use taskmanager_ui_contract::columns::{ProcessColumnSpec, find};

use super::{CPU_TOKEN, ColumnMove, NAME_TOKEN};

fn movable(spec: &ProcessColumnSpec) -> bool {
    !matches!(spec.id, NAME_TOKEN | "PID" | CPU_TOKEN)
}

/// Decode recorded tokens once. Unknown, repeated and fixed tokens cannot
/// displace columns. An omitted/new column keeps its default relative order
/// at the end of the movable sequence.
fn movable_columns(tokens: &[String]) -> Vec<&'static ProcessColumnSpec> {
    let mut columns = Vec::new();
    for spec in tokens
        .iter()
        .filter_map(|token| find(token))
        .filter(|spec| movable(spec))
    {
        if !columns.contains(&spec) {
            columns.push(spec);
        }
    }
    for spec in PROCESS_COLUMNS.iter().filter(|spec| movable(spec)) {
        if !columns.contains(&spec) {
            columns.push(spec);
        }
    }
    columns
}

pub(super) fn ordered_columns(tokens: &[String]) -> Vec<&'static ProcessColumnSpec> {
    let mut movable_columns = movable_columns(tokens).into_iter();
    PROCESS_COLUMNS
        .iter()
        .map(|spec| {
            if movable(spec) {
                movable_columns.next().unwrap_or(spec)
            } else {
                spec
            }
        })
        .collect()
}

pub(super) fn neighbor(
    columns: &[&ProcessColumnSpec],
    token: &str,
    direction: ColumnMove,
) -> Option<&'static str> {
    if !find(token).is_some_and(movable) {
        return None;
    }
    let at = columns.iter().position(|spec| spec.id == token)?;
    let spec = match direction {
        ColumnMove::Earlier => columns[..at].iter().rev().find(|spec| movable(spec))?,
        ColumnMove::Later => columns[at + 1..].iter().find(|spec| movable(spec))?,
    };
    Some(spec.id)
}

/// Scoped relative edit: a delivered step cannot silently move a different
/// pair after another layout change. Hidden neighbors still occupy a slot.
pub(super) fn swap_neighbor(
    tokens: &[String],
    token: &str,
    expected_neighbor: &str,
    direction: ColumnMove,
) -> Option<Vec<String>> {
    let mut columns = movable_columns(tokens);
    if neighbor(&columns, token, direction)? != expected_neighbor {
        return None;
    }
    let at = columns.iter().position(|spec| spec.id == token)?;
    let other = columns
        .iter()
        .position(|spec| spec.id == expected_neighbor)?;
    columns.swap(at, other);
    Some(columns.iter().map(|spec| spec.id.to_owned()).collect())
}
