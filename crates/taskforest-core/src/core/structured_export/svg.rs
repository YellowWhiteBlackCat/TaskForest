//! Pure deterministic SVG chart renderer.
//!
//! The renderer consumes validated shared chart geometry, escapes every label
//! for XML text (and rejects control characters during validation), and keeps
//! dimensions bounded by [`super::chart`] limits. Output is byte-deterministic
//! for identical specs.

use super::chart::{ChartOp, ChartScene, ChartSpec, build_chart_scene};
use super::error::StructuredExportError;
use super::schema::{
    CHART_SVG_SCHEMA_ID, MAX_EXPORT_OUTPUT_BYTES, STRUCTURED_EXPORT_SCHEMA_VERSION,
};

/// Render one chart as a self-contained SVG document.
pub fn encode_chart_svg(spec: &ChartSpec) -> Result<String, StructuredExportError> {
    let scene = build_chart_scene(spec)?;
    let mut out = String::new();
    write_root(spec, &mut out);
    write_background(&scene, &mut out);
    write_title(spec, &scene, &mut out);
    write_legend(spec, &scene, &mut out);
    write_grid(&scene, &mut out);
    write_ops(&scene, &mut out);
    out.push_str("</svg>\n");
    if out.len() > MAX_EXPORT_OUTPUT_BYTES {
        return Err(StructuredExportError::OutputLimitExceeded {
            limit: MAX_EXPORT_OUTPUT_BYTES,
        });
    }
    Ok(out)
}

fn write_root(spec: &ChartSpec, out: &mut String) {
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" data-schema=\"{}\" data-schema-version=\"{}\" data-kind=\"{}\">\n",
        spec.width,
        spec.height,
        spec.width,
        spec.height,
        CHART_SVG_SCHEMA_ID,
        STRUCTURED_EXPORT_SCHEMA_VERSION,
        spec.kind.code()
    ));
}

fn write_background(scene: &ChartScene, out: &mut String) {
    out.push_str(&format!(
        "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#ffffff\"/>\n",
        scene.width, scene.height
    ));
    out.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#f8fafc\" stroke=\"#94a3b8\" stroke-width=\"1\"/>\n",
        scene.plot_x, scene.plot_y, scene.plot_width, scene.plot_height
    ));
}

fn write_title(spec: &ChartSpec, scene: &ChartScene, out: &mut String) {
    let title_y = (scene.plot_y / 2).max(12);
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"14\" fill=\"#1f2937\">",
        scene.plot_x, title_y
    ));
    push_xml_escaped(&spec.title, out);
    out.push_str("</text>\n");
}

fn write_legend(spec: &ChartSpec, scene: &ChartScene, out: &mut String) {
    out.push_str("<g class=\"legend\">\n");
    let mut x = scene.plot_x;
    let mut y = 12i32;
    let right = scene.plot_x.saturating_add(scene.plot_width);
    for series in &spec.series {
        let chars = series.label.chars().count();
        let label_width = i32::try_from(chars.saturating_mul(6)).unwrap_or(i32::MAX);
        let entry_width = label_width.saturating_add(22);
        if x > scene.plot_x && x.saturating_add(entry_width) > right {
            x = scene.plot_x;
            y = y.saturating_add(12);
        }
        out.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"8\" height=\"8\" fill=\"{}\"/>",
            x,
            y.saturating_sub(8),
            series.color.hex()
        ));
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"10\" fill=\"#334155\">",
            x.saturating_add(11),
            y
        ));
        push_xml_escaped(&series.label, out);
        out.push_str("</text>\n");
        x = x.saturating_add(entry_width);
    }
    out.push_str("</g>\n");
}

fn write_grid(scene: &ChartScene, out: &mut String) {
    for step in 0..=4i32 {
        let y = scene.plot_y + (scene.plot_height * step) / 4;
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>\n",
            scene.plot_x + 1,
            y,
            scene.plot_x + scene.plot_width - 1,
            y
        ));
    }
}

fn write_ops(scene: &ChartScene, out: &mut String) {
    for op in &scene.ops {
        match *op {
            ChartOp::Segment {
                x1,
                y1,
                x2,
                y2,
                color,
            } => out.push_str(&format!(
                "<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" stroke=\"{}\" stroke-width=\"2\" stroke-linecap=\"round\"/>\n",
                color.hex()
            )),
            ChartOp::Bar {
                x,
                y,
                width,
                height,
                color,
            } => out.push_str(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" fill=\"{}\"/>\n",
                color.hex()
            )),
            ChartOp::Point { x, y, color } => out.push_str(&format!(
                "<circle cx=\"{x}\" cy=\"{y}\" r=\"2\" fill=\"{}\"/>\n",
                color.hex()
            )),
        }
    }
}

fn push_xml_escaped(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}
