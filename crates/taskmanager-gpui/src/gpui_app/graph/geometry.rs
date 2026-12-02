//! Immutable graph geometry and the path recipes used to rebuild it.
//!
//! The grid, reference rules and fill background are bounds/theme dependent;
//! the curve and area paths are data dependent. GPUI 0.3.15 made `Path`
//! opaque with no public translation, so the slide animation rebuilds a path
//! from its [`PathRecipe`] at a translated origin instead of mutating cached
//! triangles.

use gpui::{
    Background, Bounds, Hsla, Path, PathBuilder, Pixels, Point, Rgba, Window, linear_color_stop,
    linear_gradient, point, px,
};
use taskmanager_theme::tokens::CHART_AREA_TOP_ALPHA;
use zhuge_ui_core::curve::catmull_rom_windows;

use super::{GraphOpts, SMOOTH_TENSION, finite_sample_runs, sample_x, sample_x_slide};

pub(crate) struct GraphGeometry {
    static_geometry: GraphStaticGeometry,
    dynamic_geometry: GraphDynamicGeometry,
}

#[derive(Clone)]
pub(crate) struct GraphStaticGeometry {
    paints: Vec<GraphPaint>,
    fill: Background,
}

#[derive(Clone)]
pub(crate) struct GraphDynamicGeometry {
    paints: Vec<GraphPaint>,
}

/// How a [`GraphPaint`] path was built, so it can be rebuilt at a translated
/// origin. GPUI 0.3.15 made `Path` opaque with no public translation, so the
/// slide animation rebuilds the path from its recipe instead of mutating the
/// cached triangles in place.
#[derive(Clone)]
pub(crate) enum PathRecipe {
    /// Polyline stroke of `pts` at `width`.
    Stroke { pts: Vec<Point<Pixels>>, width: f32 },
    /// Catmull-Rom smoothed stroke of `pts` at `width`.
    SmoothStroke { pts: Vec<Point<Pixels>>, width: f32 },
    /// Filled smoothed area: curve through `pts`, closed square to `bottom`.
    SmoothFill {
        pts: Vec<Point<Pixels>>,
        run_left: Pixels,
        run_right: Pixels,
        bottom: Pixels,
    },
    /// Filled polygon of `pts`.
    Polygon { pts: Vec<Point<Pixels>> },
}

impl PathRecipe {
    fn translate_pts(pts: &[Point<Pixels>], offset: Point<Pixels>) -> Vec<Point<Pixels>> {
        pts.iter().map(|p| *p + offset).collect()
    }

    /// Build the path, translating every point by `offset` first.
    fn build(&self, offset: Point<Pixels>) -> Option<Path> {
        match self {
            Self::Stroke { pts, width } => stroke_path(&Self::translate_pts(pts, offset), *width),
            Self::SmoothStroke { pts, width } => {
                smooth_stroke_path(&Self::translate_pts(pts, offset), *width, SMOOTH_TENSION)
            }
            Self::SmoothFill {
                pts,
                run_left,
                run_right,
                bottom,
            } => {
                let pts = Self::translate_pts(pts, offset);
                if pts.len() < 2 {
                    return None;
                }
                let (ctrl_a, ctrl_b) = catmull_rom_controls(&pts, SMOOTH_TENSION)?;
                let run_left = *run_left + offset.x;
                let run_right = *run_right + offset.x;
                let bottom = *bottom + offset.y;
                let mut pb = PathBuilder::fill();
                pb.move_to(pts[0]);
                for i in 0..pts.len() - 1 {
                    pb.cubic_bezier_to(pts[i + 1], ctrl_a[i], ctrl_b[i]);
                }
                pb.line_to(point(run_right, bottom));
                pb.line_to(point(run_left, bottom));
                pb.close();
                pb.build().ok()
            }
            Self::Polygon { pts } => {
                let poly = Self::translate_pts(pts, offset);
                let mut pb = PathBuilder::fill();
                pb.add_polygon(&poly, true);
                pb.build().ok()
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct GraphPaint {
    pub(crate) path: Path,
    pub(crate) recipe: PathRecipe,
    pub(crate) color: Background,
}

impl GraphStaticGeometry {
    pub(crate) fn paint(&self, window: &mut Window) {
        paint_paths(window, &self.paints);
    }

    pub(crate) fn fill(&self) -> Background {
        self.fill
    }
}

impl GraphDynamicGeometry {
    pub(crate) fn paint(&self, window: &mut Window) {
        paint_paths(window, &self.paints);
    }

    /// Paint the cached tessellated curves translated by `offset` without
    /// rebuilding splines or re-running tessellation (the vendored gpui
    /// `Path::translate` shifts already-built triangles).
    pub(crate) fn paint_translated(&self, window: &mut Window, offset: Point<Pixels>) {
        for paint in &self.paints {
            paint.paint_translated(window, offset);
        }
    }
}

impl GraphGeometry {
    pub(crate) fn paint(&self, window: &mut Window) {
        self.static_geometry.paint(window);
        self.dynamic_geometry.paint(window);
    }
}

fn paint_paths(window: &mut Window, paints: &[GraphPaint]) {
    for paint in paints {
        window.paint_path(paint.path.clone(), paint.color);
    }
}

impl GraphPaint {
    fn paint_translated(&self, window: &mut Window, offset: Point<Pixels>) {
        match self.recipe.build(offset) {
            Some(path) => window.paint_path(path, self.color),
            None => window.paint_path(self.path.clone(), self.color),
        }
    }
}

/// Build the immutable graph scene geometry once for a given bounds/data
/// projection. The grid and fill style are static for a bounds/theme/options
/// key; the curve and area paths remain data-dependent so the scene cache can
/// rebuild only those paths when a telemetry revision advances.
pub(crate) fn build_graph_geometry(
    bounds: Bounds<Pixels>,
    samples: &[f32],
    base: Rgba,
    opts: GraphOpts,
) -> GraphGeometry {
    let static_geometry = build_graph_static_geometry(bounds, base, opts);
    let dynamic_geometry = build_graph_dynamic_geometry(
        bounds,
        samples,
        base,
        opts,
        static_geometry.fill(),
        GraphXMapping::Normal,
    );
    GraphGeometry {
        static_geometry,
        dynamic_geometry,
    }
}

/// Which x-axis mapping a dynamic scene was built with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GraphXMapping {
    /// The settled window mapping used by non-sliding graphs (`sample_x`).
    Normal,
    /// The Mission Center slide base: `capacity + 1` samples on the settled
    /// slot grid, ready to be translated left by the animation progress.
    Slide,
}

/// Build the bounds/theme-dependent portion of a graph scene: grid rules,
/// reference rules, and the fill background used by every finite run.
pub(crate) fn build_graph_static_geometry(
    bounds: Bounds<Pixels>,
    base: Rgba,
    opts: GraphOpts,
) -> GraphStaticGeometry {
    let left = bounds.origin.x;
    let top = bounds.origin.y;
    let w = bounds.size.width;
    let h = bounds.size.height;
    let right = left + w;
    let bottom = top + h;
    let static_count = opts
        .vlines
        .saturating_sub(1)
        .saturating_add(opts.hlines.saturating_sub(1))
        .saturating_add(if opts.ref_lines { 4 } else { 0 });
    let mut paints = Vec::with_capacity(static_count);

    // Faint grid.
    let grid = Rgba {
        a: opts.grid_alpha,
        ..base
    };
    if opts.vlines > 1 {
        for i in 1..opts.vlines {
            let x = left + w * (i as f32 / opts.vlines as f32);
            let pts = [point(x, top), point(x, bottom)];
            if let Some(p) = stroke_path(&pts, opts.stroke_width) {
                paints.push(GraphPaint {
                    path: p,
                    recipe: PathRecipe::Stroke {
                        pts: pts.to_vec(),
                        width: opts.stroke_width,
                    },
                    color: grid.into(),
                });
            }
        }
    }
    if opts.hlines > 1 {
        for i in 1..opts.hlines {
            let y = top + h * (i as f32 / opts.hlines as f32);
            let pts = [point(left, y), point(right, y)];
            if let Some(p) = stroke_path(&pts, opts.stroke_width) {
                paints.push(GraphPaint {
                    path: p,
                    recipe: PathRecipe::Stroke {
                        pts: pts.to_vec(),
                        width: opts.stroke_width,
                    },
                    color: grid.into(),
                });
            }
        }
    }

    // Opt-in: Mission-Center-style emphasized reference rules at 25/50/75/100%
    // of `max`. Slightly stronger than the faint base grid above, drawn in a
    // low-contrast tint of `base`. Default OFF → no visual change.
    if opts.ref_lines {
        let rl = Rgba {
            a: (opts.grid_alpha * 2.0).min(0.6),
            ..base
        };
        for frac in [0.25_f32, 0.5, 0.75, 1.0] {
            let y = bottom - h * frac;
            let pts = [point(left, y), point(right, y)];
            if let Some(p) = stroke_path(&pts, opts.stroke_width) {
                paints.push(GraphPaint {
                    path: p,
                    recipe: PathRecipe::Stroke {
                        pts: pts.to_vec(),
                        width: opts.stroke_width,
                    },
                    color: rl.into(),
                });
            }
        }
    }

    // Fill color: opt-in vertical gradient (line color @ ~0.35 alpha at the top
    // of the area → transparent at the floor), otherwise the flat `fill_alpha`
    // wash that has always been drawn. `linear_gradient(180.0, ...)` points the
    // gradient line downward (stop 0 at the path bbox top, stop 1 at the bottom),
    // per gpui's CSS-aligned angle convention. Shared with the two-series paint
    // path via [`graph_fill_background`].
    let fill = graph_fill_background(base, opts);

    GraphStaticGeometry { paints, fill }
}

/// Build only the data-dependent filled area and curve paths. `fill` comes
/// from the static scene so a new data revision does not recreate the grid or
/// gradient style before tessellating the new curve.
pub(crate) fn build_graph_dynamic_geometry(
    bounds: Bounds<Pixels>,
    samples: &[f32],
    base: Rgba,
    opts: GraphOpts,
    fill: Background,
    x_mapping: GraphXMapping,
) -> GraphDynamicGeometry {
    let left = bounds.origin.x;
    let top = bounds.origin.y;
    let w = bounds.size.width;
    let h = bounds.size.height;
    let right = left + w;
    let bottom = top + h;
    let n = samples.len();
    let mut paints = Vec::with_capacity(2);
    if n == 0 {
        return GraphDynamicGeometry { paints };
    }

    // A non-finite sample represents an explicit provider gap. Split the area
    // into finite runs so missing observations neither become zero nor connect
    // the values on either side with a misleading line.
    for run in finite_sample_runs(samples) {
        let pts = run
            .iter()
            .map(|&(index, value)| {
                let x = match x_mapping {
                    GraphXMapping::Normal => sample_x(left, w, index, n, opts.data_points),
                    GraphXMapping::Slide => sample_x_slide(left, w, index, opts.data_points, 0.0),
                };
                let yv = opts.normalized(value);
                point(x, bottom - h * yv)
            })
            .collect::<Vec<_>>();
        let run_left = pts.first().map_or(left, |point| point.x);
        let run_right = pts.last().map_or(right, |point| point.x);

        // Filled area: top edge follows the polyline (optionally smoothed),
        // then closes square to this finite run's bottom corners.
        if opts.smooth && pts.len() >= 2 {
            if let Some((ctrl_a, ctrl_b)) = catmull_rom_controls(&pts, SMOOTH_TENSION) {
                let mut pb = PathBuilder::fill();
                pb.move_to(pts[0]);
                for i in 0..pts.len() - 1 {
                    pb.cubic_bezier_to(pts[i + 1], ctrl_a[i], ctrl_b[i]);
                }
                pb.line_to(point(run_right, bottom));
                pb.line_to(point(run_left, bottom));
                pb.close();
                if let Ok(path) = pb.build() {
                    paints.push(GraphPaint {
                        path,
                        recipe: PathRecipe::SmoothFill {
                            pts: pts.clone(),
                            run_left,
                            run_right,
                            bottom,
                        },
                        color: fill,
                    });
                }
            }
        } else {
            let mut poly: Vec<Point<Pixels>> = pts.clone();
            poly.push(point(run_right, bottom));
            poly.push(point(run_left, bottom));
            let mut fill_path = PathBuilder::fill();
            fill_path.add_polygon(&poly, true);
            if let Ok(path) = fill_path.build() {
                paints.push(GraphPaint {
                    path,
                    recipe: PathRecipe::Polygon { pts: poly },
                    color: fill,
                });
            }
        }

        // Solid stroke on top (optionally smoothed).
        let stroke = if opts.smooth {
            smooth_stroke_path(&pts, opts.stroke_width, SMOOTH_TENSION)
        } else {
            stroke_path(&pts, opts.stroke_width)
        };
        if let Some(path) = stroke {
            let recipe = if opts.smooth {
                PathRecipe::SmoothStroke {
                    pts: pts.clone(),
                    width: opts.stroke_width,
                }
            } else {
                PathRecipe::Stroke {
                    pts: pts.clone(),
                    width: opts.stroke_width,
                }
            };
            paints.push(GraphPaint {
                path,
                recipe,
                color: base.into(),
            });
        }
    }

    GraphDynamicGeometry { paints }
}

/// The fill background a series' area uses: the opt-in vertical gradient, or
/// the flat `fill_alpha` wash. Shared by the static grid scene (primary
/// series) and the two-series paint path so the secondary's fill derives from
/// its own tint through the exact same rule.
pub(crate) fn graph_fill_background(base: Rgba, opts: GraphOpts) -> Background {
    if opts.gradient_fill {
        linear_gradient(
            180.0,
            linear_color_stop(Hsla::from(base).opacity(CHART_AREA_TOP_ALPHA), 0.0),
            linear_color_stop(Hsla::from(base).opacity(0.0), 1.0),
        )
    } else {
        Background::from(Rgba {
            a: opts.fill_alpha,
            ..base
        })
    }
}

pub(crate) fn stroke_path(pts: &[Point<Pixels>], width: f32) -> Option<Path> {
    if pts.is_empty() {
        return None;
    }
    let mut pb = PathBuilder::stroke(px(width));
    for (i, p) in pts.iter().enumerate() {
        if i == 0 {
            pb.move_to(*p);
        } else {
            pb.line_to(*p);
        }
    }
    pb.build().ok()
}

/// Cubic-Bézier control-point pairs for a smoothed polyline: `(ctrl_a, ctrl_b)`
/// where index `i` holds the two control points for segment `pts[i] -> pts[i+1]`.
/// Factored into a `type` alias to keep [`catmull_rom_controls`]'s signature
/// under clippy's `type_complexity` threshold.
type SmoothControls = (Vec<Point<Pixels>>, Vec<Point<Pixels>>);

/// Cubic-Bézier control points for a (uniform) Catmull-Rom spline through `pts`,
/// scaled by `tension` (see [`SMOOTH_TENSION`]). Returns `(ctrl_a, ctrl_b)` where
/// `(ctrl_a[i], ctrl_b[i])` are the two control points for the segment
/// `pts[i] -> pts[i+1]`. End segments are clamped (phantom neighbors = the
/// nearest endpoint), which keeps the spline anchored to the first/last sample
/// instead of overshooting. Returns `None` for fewer than 2 points.
///
/// Math is done in raw `f32` (via `f32::from(Pixels)`) and rebuilt with `px(..)`
/// to stay clear of `Pixels`-by-`f32` operator ambiguities; this mirrors the
/// arithmetic style already used in [`sample_at_cursor_x`].
pub(crate) fn catmull_rom_controls(pts: &[Point<Pixels>], tension: f32) -> Option<SmoothControls> {
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let f = |p: Point<Pixels>| (f32::from(p.x), f32::from(p.y));
    let mut ctrl_a = Vec::with_capacity(n - 1);
    let mut ctrl_b = Vec::with_capacity(n - 1);
    for window in catmull_rom_windows(n) {
        let (x1, y1) = f(pts[window.start]);
        let (x2, y2) = f(pts[window.end]);
        let (x0, y0) = f(pts[window.previous]);
        let (x3, y3) = f(pts[window.next]);
        let ca = point(
            px(x1 + (x2 - x0) / 6.0 * tension),
            px(y1 + (y2 - y0) / 6.0 * tension),
        );
        let cb = point(
            px(x2 - (x3 - x1) / 6.0 * tension),
            px(y2 - (y3 - y1) / 6.0 * tension),
        );
        ctrl_a.push(ca);
        ctrl_b.push(cb);
    }
    Some((ctrl_a, ctrl_b))
}

/// Like [`stroke_path`] but routes the polyline through a tension-scaled
/// Catmull-Rom spline (cubic-Bézier segments). Falls back to [`stroke_path`] for
/// fewer than 2 points so the degenerate cases render exactly as the baseline.
pub(crate) fn smooth_stroke_path(pts: &[Point<Pixels>], width: f32, tension: f32) -> Option<Path> {
    let n = pts.len();
    if n < 2 {
        return stroke_path(pts, width);
    }
    let (ctrl_a, ctrl_b) = catmull_rom_controls(pts, tension)?;
    let mut pb = PathBuilder::stroke(px(width));
    pb.move_to(pts[0]);
    for i in 0..n - 1 {
        pb.cubic_bezier_to(pts[i + 1], ctrl_a[i], ctrl_b[i]);
    }
    pb.build().ok()
}
