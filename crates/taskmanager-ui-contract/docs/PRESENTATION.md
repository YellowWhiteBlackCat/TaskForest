# Presentation resolution charter

The shared layer ADR-064 adds above the semantic contracts. It answers "求同存异"
for measurement and motion: which facts all four frontends must agree on, and
which facts each frontend owns.

## One-way layering

```text
vocabulary   buckets, classification folds, shared bands (no per-shape numbers)
   ↓
thresholds   each shape's registered bands + the reason-bearing debt census
   ↓
budget       measured slot → typed page and slot allocation
   ↓
card_flow    whole-group admission + card height clamp (one arithmetic)
   ↓
card_width   whole-column admission + header fact group (one arithmetic)
   ↓
dashboard    the product metric count + the paged metric window
   ↓
parity       probe grid and the unexplained-difference rule
sizes        control-role matrix and hit-target floor
motion       motion-role/curve matrix and forbidden sites
resolution   the frame's resolved facts and the re-deriving verifier
load_tiers   the per-core load-tier band edges + the clamp-and-bucket fold
```

## The dashboard metric window is one count

The dashboard shows the product's timeline metrics. WHICH metrics exist is a
semantic fact owned by the application layer (`TimelineMetric::ALL`); HOW MANY
metric cards a shape may draw, and WHERE a paged window may start, is a
presentation fact. `presentation::dashboard` derives the count from that set
(`DASHBOARD_METRIC_COUNT`), derives the group cap from the count
(`max_metric_groups`), and owns the window arithmetic
(`DashboardMetricWindow`: resolve, page, and the metric order). The shapes
spend the verdict instead of restating a number, so a shape that pages by one
window and a shape that pages by one metric differ by a declared step, never
by a second count.

## Card flow is one admission rule

`card_flow` owns the arithmetic the NSH desktop surface needs when a page
paints cards instead of rows: how many COMPLETE groups fit in a measured
slot, and the minimum height one card keeps inside it. A group is admitted
only when the whole group fits; an admitted group's height is the leftover
space shared out and clamped into the card's own floor and ceiling. The
resulting `card_height` is a FLOOR, not an exact admitted height: the NSH host
gives each admitted group an elastic line and spends `card_height` as the
card's minimum, so the card grows into the remaining slot instead of leaving
an unpainted band below the last row. Shapes with a compact focus
presentation use `admit_card_flow`: after whole groups stop fitting, it
admits one complete focus card only when that card's own floor fits;
otherwise the caller degrades to its dense form. The shape supplies its
measured adaptive slot, optional leading chrome, and card footprints. The
contract owns the rung order and never squeezes a card. A shape that caps the
group count (a page that shows at most four metrics) says so with
`admit_card_groups_capped`; the cap is product content, not a layout fact.

## Card width is the same whole-group law on the other axis

`card_width` owns how many WHOLE card columns one admitted group row may
paint. The shape lifts its own measured card floor, gap, bucket-label floor
and (when a bucket is truncated) overflow-action floor into
`CardRowWidthSpec`; the contract answers `Full { columns }`, `SingleColumn`
or `Degrade`. The header is a separate whole group above the row: its label
and overflow action are charged together before any card column, so a narrow
right edge degrades the lane instead of clipping the last card or the action
that says which rows the lane left out. A frontend binds this verdict, never
a second "how many columns fit" ladder.

The header is a typed fact with an ABSENT variant (`CardRowHeader::Plain`):
a plain grid of equal cards has no group header and no overflow action, yet
it spends the SAME share arithmetic (`card_width_in_row`) as the bucketed
lane. `CardGridWidthSpec` and `admit_card_grid_width` admit that shape into
a measured slot, so neither the dashboard metric row nor the GPU insight row
keeps its own one-line share formula. `chrome_rows` owns the complementary
vertical fact: the fixed chrome rows a page paints above its content are the
theme's control-ladder extent over the lines they wrap into, never
page-local literals. A frontend lifts its theme axis at its binding seam,
owns only the label-width wrap point, and paints each row with the reserved
height as its minimum.

The elevation ladder a card wears is a different fact and lives with the
theme's glass tiers: `taskmanager-theme` owns the two-layer shadow ink and
geometry, and each renderer binding projects it (a renderer that paints one
shadow quad folds the two layers into one alpha-weighted quad). No frontend
owns a second shadow ladder.

Intent, metric and classification are shared ("求同"). Units, chrome deduction
and realization belong to the surface ("存异"): NSH window rem through its GPUI
host, TUI terminal cells. A product surface consumes the verdict;
it never re-derives a bucket, padding, rung, control measurement or motion class.

## Numbers have one owner; roles have another

ADR-063 keeps every design number and axis token codec in `taskmanager-theme`.
This crate is the publishable ROLE owner and stays independent of that codec:
the theme's values enter the fold as `UiSizePoint`, `DensityPoint` and
`MotionDurations` lifted at each frontend's `presentation_binding.rs`. The
frontend applies the theme's `MotionPolicy` to a duration class before the
contract sees it. This keeps the released crate publishable without widening
the published surface to the non-published theme crate, and a gate welds the
lift to the real ladder on every frontend.

## Divergence is a registered fact

A deliberate per-shape difference is an explicit row in `thresholds` with an
architecture driver, or an `unrecorded:` debt cell in the census. The probe
grid computes `unexplained_differences(left, right)`; "(NSH parity)" prose is
not evidence (ARCH § 8.3).
`load_tiers` applies the same discipline to the per-core load band: TUI paints
the reference edges, and NSH declares the axis absent because its host matrix
tints by CPU type. The ink each tier wears and the
missing-sample convention stay per-shape bindings with one settled rule: the
calm tier binds the theme's success ink and an unobserved reading binds the
dim missing ink, because the theme reserves the accent for interactive states
and a positive state never borrows it.

The census is answered cell by cell, never surface by surface. A cell closes
when the declaration says what the surface really spends: the number it
subtracts is bound from the registry into its own `const`, the mechanism that
replaces a band is named, or the row stays `unrecorded:` debt. NSH spends the
shared desktop baselines and declares measured-chrome axes absent; TUI
declares every desktop-only band absent with its terminal-row mechanism. The
frame's typed verdict is the only input page markers consume; the raw window
height never decides a group.

## Evidence

A capture that paints a frame also records the presentation facts it resolved.
`resolution` re-runs the shared folds on those recorded inputs, so a PNG alone
is no longer proof the shared measurement contract was painted. The capture
receipt carries a source digest and a resolution digest matched against the
current build; the quick gate runs the guard's self-test and the standard gate
verifies real receipts when `target/capture-receipts` exists.

## Checks

- `cargo nextest run -p taskmanager-ui-contract -j 4` — the in-crate vocabulary,
  threshold, budget and parity folds.
- `cargo nextest run -p taskmanager-gates --test logic -j 4 presentation` —
  the cross-crate theme weld, two-surface resolution, and capture records.
- `scripts/quality/presentation_resolution_guard.py --self-test` — receipt
  shape, digest and two-surface coverage.
- `scripts/capture_publish.py --self-test` — the capture provenance block.

Shell-facing layout work also follows
[`docs/ELASTIC_LAYOUT_PLAYBOOK.md`](../../../docs/ELASTIC_LAYOUT_PLAYBOOK.md).
