//! Neutral process-table column vocabulary.
//!
//! Single source of truth for the column semantics every frontend table
//! agrees on: which columns exist, their stable identity tokens, canonical
//! order, default widths, numeric alignment, and hideability. Frontend column
//! enums (GPUI `SortCol`, the Iced/TUI column models) map their variants onto
//! these tokens and delegate the shared semantics here instead of carrying
//! private copies that drift.
//! The table's column-width RESIZE policy (minimum / maximum / keyboard step)
//! lives here as well: it is one policy every frontend reads, not a per-column
//! fact. The graphical band layout — each column's content floor, the gap
//! ladder, the marker cell and the identity column's elastic range — is also
//! owned here by [`ProcessTableLayout`], so a frontend never forks the width
//! arithmetic.
//!
//! The `id` tokens are spelled exactly like the persisted process-view
//! sort/hidden-columns config tokens, so persisted settings, the contract,
//! and every frontend enum agree on one string per column.

/// The process table's column-width POLICY — the single authority.
///
/// These are the RESIZE limits: how far a user may drag a column's edge, and
/// how far one keyboard step moves it. Every frontend reads these constants,
/// so the same drag behaves the same everywhere. The separate LAYOUT floors
/// (how wide each column must be to show its content, and how the identity
/// column absorbs the leftover) live in [`ProcessTableLayout`]: a layout
/// decision shared by every graphical frontend, not a per-frontend copy.
pub const COLUMN_WIDTH_MIN: f32 = 10.0;
/// The widest a column may become when resizing.
pub const COLUMN_WIDTH_MAX: f32 = 1200.0;
/// The width change one keyboard resize step applies.
pub const COLUMN_WIDTH_KEYBOARD_STEP: f32 = 10.0;

/// The resize arithmetic one column-width surface applies.
///
/// The bounds live in the caller's unit: the graphical frontends use the
/// shared pixel policy, while a terminal passes its own cell policy. The
/// CLAMP and STEP semantics are shared either way, so a drag and a keyboard
/// step can never disagree about how a width moves or where it stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnResizePolicy {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl ColumnResizePolicy {
    /// The shared process-column pixel policy.
    pub const PROCESS: Self = Self {
        min: COLUMN_WIDTH_MIN,
        max: COLUMN_WIDTH_MAX,
        step: COLUMN_WIDTH_KEYBOARD_STEP,
    };

    /// Clamp one width into the policy's bounds (an inverted pair is
    /// normalized so `max` never sits below `min`).
    #[must_use]
    pub fn clamp(self, width: f32) -> f32 {
        width.clamp(self.min, self.max.max(self.min))
    }

    /// Apply one pointer-drag delta from the session's anchored width.
    #[must_use]
    pub fn drag(self, current: f32, delta: f32) -> f32 {
        self.clamp(current + delta)
    }

    /// Apply `steps` keyboard resize steps.
    #[must_use]
    pub fn step(self, current: f32, steps: i32) -> f32 {
        self.clamp(current + steps as f32 * self.step)
    }
}

/// The width after moving `start_width` by `cursor - anchor`.
///
/// This is geometry, not [`ColumnResizePolicy::drag`]: the policy applies the
/// shared min/max/step decision, while this function only turns a pointer
/// position into a delta from the position where the drag began. The first
/// cursor position *is* the anchor and produces no movement: a drag that has
/// not started cannot pretend to have moved the column. Both the GPUI
/// component layer and the Bevy table used to carry byte-identical private
/// copies of this law.
#[must_use]
pub fn width_from_drag(start_width: f32, anchor: &mut Option<f32>, cursor: f32) -> f32 {
    let origin = *anchor.get_or_insert(cursor);
    start_width + (cursor - origin)
}

/// One process-table column, described toolkit-neutrally.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessColumnSpec {
    /// Stable identity token (also the persisted config spelling).
    pub id: &'static str,
    /// Default cell width in device-independent pixels.
    pub default_width: f32,
    /// Numeric columns right-align their cells so digits line up vertically.
    pub numeric: bool,
    /// Whether a column picker may hide this column. The identity column
    /// (`Name`) is always visible and therefore not hideable.
    pub hideable: bool,
}

/// The complete column inventory in canonical order: Name → User → PID →
/// Threads → StartTime → Status → CPU → Memory → Swap → MemoryPss → DiskRead →
/// DiskWrite → Network → CPUTime → FDs → Nice (Swap and MemoryPss follow Memory
/// so memory resources stay adjacent). Values mirror the GPUI processes table
/// this vocabulary was extracted from; adopting frontends must not carry diverging copies.
///
/// The `default_width` values are the CONTENT floors, not the painted widths:
/// a numeric column is sized to what it actually shows (a percentage, a PID, a
/// byte figure) and the identity column is sized to a real process name.
/// [`ProcessTableLayout`] turns these floors into the painted band for one
/// measured viewport, so no frontend re-derives the arithmetic.
///
/// The floors are measured against the table's dense BODY rung (13 px logical)
/// in the product font (MiSans), one rung below the 16 px product body: a
/// digit or latin character is ~7.3 px and a CJK character ~12.2 px of ink
/// there — the 16 px capture measurements (9 / 9 / 15 px) scaled by 13/16.
/// A floor is the widest header or value the column can carry, plus slack.
/// A column wider than its content wastes the identity column's room; a
/// narrower one clips a real value into an ellipsis, which the capture gate
/// treats as a defect.
pub const PROCESS_COLUMNS: &[ProcessColumnSpec] = &[
    // The identity column is FLEXIBLE: its floor is the width a normal
    // process name needs ("NetworkManager" measures ~106 px of ink plus the
    // tree indentation), so a reader never has to guess what a truncated
    // "NetworkMa..." stands for.
    ProcessColumnSpec {
        id: "Name",
        default_width: 120.0,
        numeric: false,
        hideable: false,
    },
    // "devuser" measures ~54 px of ink.
    ProcessColumnSpec {
        id: "User",
        default_width: 58.0,
        numeric: false,
        hideable: true,
    },
    // A PID is up to five digits ≈ 37 px.
    ProcessColumnSpec {
        id: "PID",
        default_width: 42.0,
        numeric: true,
        hideable: true,
    },
    // A thread count is up to five digits ≈ 37 px.
    ProcessColumnSpec {
        id: "Threads",
        default_width: 42.0,
        numeric: true,
        hideable: true,
    },
    // A local "HH:MM" start ≈ 34 px.
    ProcessColumnSpec {
        id: "StartTime",
        default_width: 40.0,
        numeric: false,
        hideable: true,
    },
    // "Running" ≈ 47 px.
    ProcessColumnSpec {
        id: "Status",
        default_width: 52.0,
        numeric: false,
        hideable: true,
    },
    // A share is up to "100.0%" ≈ 46 px.
    ProcessColumnSpec {
        id: "CPU",
        default_width: 50.0,
        numeric: true,
        hideable: true,
    },
    // A byte figure is up to "842.0 MiB" ≈ 68 px.
    ProcessColumnSpec {
        id: "Memory",
        default_width: 74.0,
        numeric: true,
        hideable: true,
    },
    // Header "交换空间" ≈ 49 px; values up to "12.6 GiB" ≈ 55 px.
    ProcessColumnSpec {
        id: "Swap",
        default_width: 62.0,
        numeric: true,
        hideable: true,
    },
    // "12.6 MiB" ≈ 55 px; wide values match Memory.
    ProcessColumnSpec {
        id: "MemoryPss",
        default_width: 62.0,
        numeric: true,
        hideable: true,
    },
    // A rate is up to "115.0 MiB/s" ≈ 75 px.
    ProcessColumnSpec {
        id: "DiskRead",
        default_width: 80.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "DiskWrite",
        default_width: 80.0,
        numeric: true,
        hideable: true,
    },
    // Rate values up to "115.0 MiB/s" ≈ 75 px.
    ProcessColumnSpec {
        id: "Network",
        default_width: 78.0,
        numeric: true,
        hideable: true,
    },
    // Header "CPU 时间" (zh) / "CPU time" (en) ≈ 53–59 px; values "30d 23h" ≈ 44 px.
    ProcessColumnSpec {
        id: "CPUTime",
        default_width: 64.0,
        numeric: true,
        hideable: true,
    },
    // A descriptor count is up to five digits ≈ 37 px.
    ProcessColumnSpec {
        id: "FDs",
        default_width: 42.0,
        numeric: true,
        hideable: true,
    },
    // Header "优先级" ≈ 37 px dominates; values "-20" … "19" ≈ 22 px.
    ProcessColumnSpec {
        id: "Nice",
        default_width: 40.0,
        numeric: true,
        hideable: true,
    },
];

/// Optional process-table columns contributed by the 0.9.0 competitive-parity
/// capability cluster (UIFRAME-161). They are registered here so every
/// frontend binds one token vocabulary; the existing `PROCESS_COLUMNS` band
/// stays unchanged until a consuming surface admits these columns through the
/// elastic-layout playbook.
pub const EXTENDED_PROCESS_COLUMNS: &[ProcessColumnSpec] = &[
    ProcessColumnSpec {
        id: "NpuUtilization",
        default_width: 62.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "NpuEngine",
        default_width: 88.0,
        numeric: false,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "NpuMemory",
        default_width: 70.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "GpuEngine",
        default_width: 62.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "GpuEngineKind",
        default_width: 76.0,
        numeric: false,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "EnergyImpact",
        default_width: 66.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "Wakeups",
        default_width: 58.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "SleepInhibit",
        default_width: 72.0,
        numeric: false,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "VirtualMemory",
        default_width: 74.0,
        numeric: true,
        hideable: true,
    },
    ProcessColumnSpec {
        id: "WaitChannel",
        default_width: 86.0,
        numeric: false,
        hideable: true,
    },
];

/// Look up one column by its stable token.
#[must_use]
pub fn find(id: &str) -> Option<&'static ProcessColumnSpec> {
    PROCESS_COLUMNS.iter().find(|spec| spec.id == id)
}

/// Look up one base or extended process column by its stable token.
#[must_use]
pub fn find_any(id: &str) -> Option<&'static ProcessColumnSpec> {
    PROCESS_COLUMNS
        .iter()
        .chain(EXTENDED_PROCESS_COLUMNS)
        .find(|spec| spec.id == id)
}

/// The gap between two adjacent table columns, in the graphical shapes' px.
///
/// The gap is the column's own breathing room and the width of its resize
/// handle: it is charged once between two columns, and once before the
/// first one (the marker cell's neighbour). At the dense table rung a 3 px
/// handle keeps a 1 px rule plus 2 px hit slop while saving 17 px across the
/// sixteen-column band.
pub const PROCESS_COLUMN_GAP: f32 = 3.0;
/// The width of the focus/mark marker cell every table row opens with
/// (a 13 px glyph plus slack).
pub const PROCESS_SELECTION_WIDTH: f32 = 12.0;
/// The width of the CPU column's inline trend span, painted beside its value:
/// twelve sparkline cells at the dense rung.
pub const PROCESS_TREND_WIDTH: f32 = 36.0;

/// The identity column's token: the one column that is never hidden and never
/// resized, because it takes the leftover width of the band.
pub const PROCESS_NAME_TOKEN: &str = "Name";
/// The CPU column's token: the one column that also carries a trend span.
pub const PROCESS_CPU_TOKEN: &str = "CPU";

/// The measured facts one process table's width budget is folded from.
///
/// The budget is pure arithmetic over logical px, so the desktop shell and
/// the terminal agree on WHICH columns exist and what each one needs, while
/// each shape spends the remainder in its own unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcessTableLayout {
    /// The width the row marker cell occupies before the first column.
    pub selection_width: f32,
    /// The gap charged between two adjacent columns.
    pub column_gap: f32,
    /// The width the CPU column's trend span occupies beside its value.
    pub trend_width: f32,
    /// The width the identity column keeps when the band has no room left.
    pub name_floor: f32,
    /// The widest the identity column may become when the band is very wide.
    pub name_ceiling: f32,
}

impl ProcessTableLayout {
    /// The shared graphical layout: the px gaps the desktop shapes paint.
    #[must_use]
    pub const fn graphical() -> Self {
        Self {
            selection_width: PROCESS_SELECTION_WIDTH,
            column_gap: PROCESS_COLUMN_GAP,
            trend_width: PROCESS_TREND_WIDTH,
            name_floor: PROCESS_COLUMNS[0].default_width,
            name_ceiling: 640.0,
        }
    }

    /// The width the band paints BEFORE the identity column: the marker cell,
    /// one gap before every column (the identity column's included), each
    /// column's own width, and the CPU column's trend span.
    ///
    /// `columns` yields `(token, width)` for every visible column in band
    /// order, with the width already resolved (a persisted override or a drag
    /// preview). The CPU column's trend span is a sibling cell in the row, so
    /// it carries its own gap as well.
    ///
    /// This is the ONE arithmetic for the band: a frontend with live widths
    /// and a contract test with the floors call the same function, so the
    /// painted width and the budget can never disagree.
    #[must_use]
    pub fn fixed_width<'a>(&self, columns: impl IntoIterator<Item = (&'a str, f32)>) -> f32 {
        let mut fixed = self.selection_width;
        for (token, width) in columns {
            fixed += self.column_gap;
            if token == PROCESS_NAME_TOKEN {
                continue;
            }
            fixed += width;
            if token == PROCESS_CPU_TOKEN {
                fixed += self.column_gap + self.trend_width;
            }
        }
        fixed
    }

    /// The band's fixed width when every column sits at its contract floor.
    #[must_use]
    pub fn fixed_floor_width(&self) -> f32 {
        self.fixed_width(
            PROCESS_COLUMNS
                .iter()
                .map(|spec| (spec.id, spec.default_width)),
        )
    }

    /// The width the identity column takes in a band of `available` px whose
    /// other columns already need `fixed` px.
    ///
    /// The identity column is the FLEXIBLE one: it takes whatever the other
    /// columns do not need, bounded below by its floor (a real process name)
    /// and above by its ceiling (so the values never drift away from the
    /// names they belong to on a very wide window). A band too narrow for
    /// the floor still returns the floor — the table then scrolls instead of
    /// painting a name column narrower than a real process name.
    #[must_use]
    pub fn name_width(&self, available: f32, fixed: f32) -> f32 {
        (available - fixed).clamp(self.name_floor, self.name_ceiling)
    }

    /// The total painted width of a band whose other columns need `fixed` px.
    #[must_use]
    pub fn band_width(&self, available: f32, fixed: f32) -> f32 {
        fixed + self.name_width(available, fixed)
    }

    /// Whether the whole visible band fits into `available` px without a
    /// horizontal scroll.
    ///
    /// This is the admission every graphical table asks before it paints: a
    /// band that does not fit is not silently clipped — the caller either
    /// scrolls it or admits fewer columns.
    #[must_use]
    pub fn fits(&self, available: f32, fixed: f32) -> bool {
        self.band_width(available, fixed) <= available
    }
}

#[cfg(test)]
#[path = "../tests/headless/ui_columns.rs"]
mod tests;
