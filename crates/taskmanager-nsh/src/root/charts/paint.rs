//! One chart grid for paint and pointer resolution. Positions are stored
//! as offsets from the right so shorter lanes and growing windows line up.

use nsh_core::SvgPaint;
use nsh_core::geometry::px;
use nsh_core::prelude::*;
use taskmanager_shell::presentation::{ChartSlots, finite_max_floored};
use zhuge_ui_core::value::interval_fraction;

use taskmanager_nsh_surface::bridge::chart_cards::Traces;

/// The canvas is the desktop adapter for a shared plot, not a data owner.
pub(super) trait TracePaint: Sized {
    fn draw(
        self,
        peak: f32,
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
    ) -> Painter {
        self.draw_range([0.0, peak], width, height, capacity, hover)
    }

    fn draw_range(
        self,
        axis: [f32; 2],
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
    ) -> Painter;
}

impl TracePaint for Traces<'_> {
    fn draw_range(
        self,
        [low, peak]: [f32; 2],
        width: f32,
        height: f32,
        capacity: usize,
        hover: Option<usize>,
    ) -> Painter {
        let count = self.span();
        if count == 0 || !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0
        {
            return Painter::new();
        }
        let top = if peak.is_finite() && peak > 0.0 {
            peak
        } else {
            finite_max_floored(1.0, self.primary)
        };
        let low = if low.is_finite() && low < top {
            low
        } else {
            0.0
        };
        let y = |value| height * (1.0 - interval_fraction(value, low, top, 0.0));
        let point = |drawing: Painter, x: f32, value, diameter: f32| {
            let side = diameter.min(width).min(height);
            drawing.fill_rect(
                (x - side / 2.0).clamp(0.0, width - side),
                (y(value) - side / 2.0).clamp(0.0, height - side),
                side,
                side,
            )
        };
        let mut drawing = Painter::new()
            .stroke_style_from_view(SvgPaint::CurrentColor)
            .fill_style_from_view(SvgPaint::CurrentColor);
        let dotted = [px(2.0), px(3.0)];
        let dashed = [px(6.0), px(4.0)];
        // Dash is canvas state, not path state: explicitly return to solid.
        for (samples, weight, dash) in [
            (self.aggregate, 1.0, dotted.as_slice()),
            (self.secondary, 1.5, dashed.as_slice()),
            (self.primary, 2.0, &[][..]),
        ] {
            if samples.is_empty() {
                continue;
            }
            let slots = ChartSlots::new(samples.len(), capacity.max(count), width);
            drawing = drawing.begin_path().line_width(weight).line_dash(dash);
            let mut pen_down = false;
            for (index, &sample) in samples.iter().enumerate() {
                if !sample.is_finite() {
                    pen_down = false;
                    continue;
                }
                let x = slots.x(index);
                if pen_down {
                    drawing = drawing.line_to(x, y(sample));
                } else if samples.get(index + 1).is_some_and(|next| next.is_finite()) {
                    drawing = drawing.move_to(x, y(sample));
                } else {
                    // A single reading (including a genuine zero) has no
                    // segment. Give it a visible point without filling a gap.
                    drawing = point(drawing, x, sample, 3.0);
                }
                pen_down = true;
            }
            drawing = drawing.stroke();
        }
        let Some(offset) = hover.filter(|offset| *offset < count) else {
            return drawing;
        };
        let values = self.at(offset);
        if values.iter().all(Option::is_none) {
            return drawing;
        }
        let x = ChartSlots::new(count, capacity, width).x(count - 1 - offset);
        let rule = 1.0_f32.min(width);
        drawing = drawing
            .global_alpha(0.5)
            .fill_rect((x - rule / 2.0).clamp(0.0, width - rule), 0.0, rule, height)
            .global_alpha(1.0);
        for value in values.into_iter().flatten() {
            drawing = point(drawing, x, value, 5.0);
        }
        drawing
    }
}
