//! test-intent: behavior
//!
//! Behavior of deterministic SVG chart rendering, pure PNG encoding, and
//! shared chart validation. The PNG parser below is an independent oracle: it
//! validates signature, chunk CRCs, IHDR fields, stored-DEFLATE decompression,
//! Adler-32, scanline filter bytes, and reconstructed RGB pixels without calling
//! production CRC/Adler helpers.

use taskforest_core::core::structured_export::{
    CHART_PNG_SCHEMA_ID, CHART_SVG_SCHEMA_ID, ChartColor, ChartKind, ChartLabelRole, ChartPoint,
    ChartSeries, ChartSpec, MAX_CHART_DIMENSION, MAX_CHART_LABEL_CHARS,
    MAX_CHART_POINTS_PER_SERIES, MAX_CHART_SERIES, PNG_SIGNATURE, RgbBitmap,
    STRUCTURED_EXPORT_SCHEMA_VERSION, StructuredExportError, crc32_png, encode_chart_png,
    encode_chart_svg, encode_png,
};

const RED: ChartColor = ChartColor::new(200, 30, 40);
const WHITE: ChartColor = ChartColor::new(255, 255, 255);
const BLACK: ChartColor = ChartColor::new(0, 0, 0);

struct DecodedPng {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 3]>,
    chunk_types: Vec<String>,
    text: Vec<(String, String)>,
}

fn independent_crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn independent_adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn parse_zlib_stored(zlib: &[u8]) -> Vec<u8> {
    assert!(zlib.len() >= 6);
    let cmf = zlib[0];
    let flg = zlib[1];
    assert_eq!(cmf & 0x0F, 8, "deflate method");
    assert_eq!(
        (u16::from(cmf) * 256 + u16::from(flg)) % 31,
        0,
        "zlib header checksum"
    );
    let mut offset = 2usize;
    let mut out = Vec::new();
    loop {
        let header = zlib[offset];
        offset += 1;
        let bfinal = header & 1 == 1;
        assert_eq!((header >> 1) & 0x03, 0, "only stored blocks");
        assert_eq!(header >> 3, 0, "unused header bits must be zero");
        let len = u16::from_le_bytes([zlib[offset], zlib[offset + 1]]);
        let nlen = u16::from_le_bytes([zlib[offset + 2], zlib[offset + 3]]);
        offset += 4;
        assert_eq!(nlen, !len, "LEN/NLEN complement");
        let length = usize::from(len);
        assert!(offset + length <= zlib.len(), "stored block bounds");
        out.extend_from_slice(&zlib[offset..offset + length]);
        offset += length;
        if bfinal {
            break;
        }
    }
    let adler = u32::from_be_bytes([
        zlib[offset],
        zlib[offset + 1],
        zlib[offset + 2],
        zlib[offset + 3],
    ]);
    offset += 4;
    assert_eq!(offset, zlib.len(), "no trailing zlib bytes");
    assert_eq!(adler, independent_adler32(&out), "Adler-32");
    out
}

fn parse_png(bytes: &[u8]) -> DecodedPng {
    assert!(bytes.len() > 8);
    assert_eq!(&bytes[..8], PNG_SIGNATURE.as_slice(), "PNG signature");
    let mut offset = 8usize;
    let mut chunk_types = Vec::new();
    let mut idat = Vec::new();
    let mut text = Vec::new();
    let mut ihdr: Option<Vec<u8>> = None;
    while offset < bytes.len() {
        let length = usize::try_from(u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]))
        .expect("u32 length fits usize");
        offset += 4;
        let chunk_start = offset;
        let kind = &bytes[offset..offset + 4];
        offset += 4;
        let data_end = offset + length;
        assert!(data_end + 4 <= bytes.len(), "chunk bounds");
        let data = &bytes[offset..data_end];
        offset = data_end;
        let stored_crc = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        offset += 4;
        assert_eq!(
            stored_crc,
            independent_crc32(&bytes[chunk_start..data_end]),
            "chunk CRC for {:?}",
            std::str::from_utf8(kind).unwrap_or("bad")
        );
        let type_name = std::str::from_utf8(kind)
            .expect("ascii chunk type")
            .to_owned();
        chunk_types.push(type_name);
        match kind {
            b"IHDR" => ihdr = Some(data.to_vec()),
            b"IDAT" => idat.extend_from_slice(data),
            b"tEXt" => {
                let nul = data.iter().position(|&byte| byte == 0).expect("tEXt nul");
                let keyword = String::from_utf8(data[..nul].to_vec()).expect("keyword");
                let value = String::from_utf8(data[nul + 1..].to_vec()).expect("text");
                text.push((keyword, value));
            }
            _ => {}
        }
    }
    assert_eq!(offset, bytes.len());
    assert_eq!(chunk_types.first().map(String::as_str), Some("IHDR"));
    assert_eq!(chunk_types.last().map(String::as_str), Some("IEND"));
    let ihdr = ihdr.expect("IHDR present");
    assert_eq!(ihdr.len(), 13);
    let width = u32::from_be_bytes([ihdr[0], ihdr[1], ihdr[2], ihdr[3]]);
    let height = u32::from_be_bytes([ihdr[4], ihdr[5], ihdr[6], ihdr[7]]);
    assert_eq!(&ihdr[8..], &[8u8, 2, 0, 0, 0][..], "RGB8, no interlace");
    let raw = parse_zlib_stored(&idat);
    let width_usize = usize::try_from(width).expect("width");
    let height_usize = usize::try_from(height).expect("height");
    let stride = 1 + width_usize * 3;
    assert_eq!(raw.len(), height_usize * stride, "scanline byte count");
    let mut pixels = Vec::with_capacity(width_usize * height_usize);
    for row in raw.chunks_exact(stride) {
        assert_eq!(row[0], 0, "filter type 0");
        let (pixels_in_row, remainder) = row[1..].as_chunks::<3>();
        assert!(remainder.is_empty(), "RGB row remainder");
        for pixel in pixels_in_row {
            pixels.push(*pixel);
        }
    }
    DecodedPng {
        width,
        height,
        pixels,
        chunk_types,
        text,
    }
}

fn pixel_at(decoded: &DecodedPng, x: u32, y: u32) -> [u8; 3] {
    let width = usize::try_from(decoded.width).expect("width");
    let index = usize::try_from(y).expect("y") * width + usize::try_from(x).expect("x");
    decoded.pixels[index]
}

fn series(points: Vec<ChartPoint>) -> ChartSeries {
    ChartSeries::new("cpu", RED, points)
}

#[test]
fn png_encoder_emits_valid_chunk_structure_and_round_trips_pixels() {
    let mut bitmap = RgbBitmap::new(3, 2, ChartColor::new(10, 20, 30)).expect("bitmap");
    bitmap.set_pixel(1, 1, RED);
    let bytes = encode_png(&bitmap).expect("png");
    assert_eq!(bytes, encode_png(&bitmap).expect("deterministic"));
    let decoded = parse_png(&bytes);
    assert_eq!((decoded.width, decoded.height), (3, 2));
    let chunk_names: Vec<&str> = decoded.chunk_types.iter().map(String::as_str).collect();
    assert_eq!(chunk_names, vec!["IHDR", "IDAT", "IEND"]);
    assert_eq!(decoded.pixels.len(), 6);
    assert_eq!(decoded.pixels[0], [10, 20, 30]);
    assert_eq!(decoded.pixels[3], [10, 20, 30]);
    assert_eq!(decoded.pixels[4], [200, 30, 40]);
    assert_eq!(decoded.pixels[5], [10, 20, 30]);
    assert_eq!(crc32_png(b"IEND"), 0xAE42_6082);
    assert_eq!(crc32_png(b"123456789"), 0xCBF4_3926);
}

#[test]
fn bitmap_dimensions_are_bounded_and_drawing_clips() {
    assert!(matches!(
        RgbBitmap::new(0, 1, WHITE),
        Err(StructuredExportError::InvalidBitmapDimensions { .. })
    ));
    assert!(matches!(
        RgbBitmap::new(MAX_CHART_DIMENSION + 1, 1, WHITE),
        Err(StructuredExportError::InvalidBitmapDimensions { .. })
    ));
    assert!(matches!(
        RgbBitmap::new(4096, 4096, WHITE),
        Err(StructuredExportError::InvalidBitmapDimensions { .. })
    ));

    let mut filled = RgbBitmap::new(4, 4, WHITE).expect("bitmap");
    filled.fill_rect(-20, -20, 200, 200, BLACK);
    assert!(
        filled
            .pixels()
            .as_chunks::<3>()
            .0
            .iter()
            .all(|pixel| pixel == &[0u8, 0, 0])
    );

    let mut lines = RgbBitmap::new(4, 4, WHITE).expect("bitmap");
    lines.draw_line(-5, 0, 10, 10, BLACK);
    assert!(
        lines
            .pixels()
            .as_chunks::<3>()
            .0
            .iter()
            .all(|pixel| pixel == &[255u8, 255, 255]),
        "out-of-canvas line must be ignored"
    );
    lines.draw_line(0, 0, 3, 3, BLACK);
    for diagonal in 0..4usize {
        let index = diagonal * 4 + diagonal;
        assert_eq!(
            &lines.pixels()[index * 3..index * 3 + 3],
            &[0u8, 0, 0][..],
            "diagonal pixel {diagonal}"
        );
    }
}

#[test]
fn chart_svg_escapes_labels_and_breaks_lines_at_missing_points() {
    let spec = ChartSpec::new(
        "<Chart & \"test\">",
        ChartKind::Line,
        320,
        180,
        vec![ChartSeries::new(
            "</text><script>alert(1)</script>",
            RED,
            vec![
                ChartPoint::observed(1_000, 10.0),
                ChartPoint::missing(2_000),
                ChartPoint::observed(3_000, 30.0),
            ],
        )],
    );
    let svg = encode_chart_svg(&spec).expect("svg");
    assert!(svg.starts_with("<svg "));
    assert!(svg.ends_with("</svg>\n"));
    assert!(svg.contains("data-schema=\"taskforest.chart-svg.v1\""));
    assert!(svg.contains("data-schema-version=\"1\""));
    assert!(svg.contains("width=\"320\" height=\"180\""));
    assert!(svg.contains("&lt;Chart &amp; &quot;test&quot;&gt;"));
    assert!(svg.contains("&lt;/text&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!svg.contains("<script>"));
    assert!(!svg.contains("</text><script"));
    assert_eq!(svg.matches("<circle").count(), 2);
    assert!(
        !svg.contains("stroke=\"#c81e28\""),
        "gap must break the path"
    );
    assert!(svg.contains("fill=\"#c81e28\""));
    assert_eq!(svg, encode_chart_svg(&spec).expect("deterministic"));

    let connected = ChartSpec::new(
        "cpu",
        ChartKind::Line,
        320,
        180,
        vec![series(vec![
            ChartPoint::observed(1_000, 10.0),
            ChartPoint::observed(2_000, 20.0),
            ChartPoint::observed(3_000, 30.0),
        ])],
    );
    let connected_svg = encode_chart_svg(&connected).expect("svg");
    assert_eq!(connected_svg.matches("<circle").count(), 0);
    assert!(connected_svg.contains("stroke=\"#c81e28\""));
    assert_eq!(CHART_SVG_SCHEMA_ID, "taskforest.chart-svg.v1");
}

#[test]
fn chart_svg_bar_chart_skips_missing_values() {
    let spec = ChartSpec::new(
        "bars",
        ChartKind::Bar,
        320,
        180,
        vec![series(vec![
            ChartPoint::observed(1_000, 20.0),
            ChartPoint::missing(2_000),
            ChartPoint::observed(3_000, 40.0),
        ])],
    );
    let svg = encode_chart_svg(&spec).expect("bar svg");
    assert!(svg.contains("data-kind=\"bar\""));
    let after_legend = svg.split("</g>").nth(1).unwrap_or_default();
    assert_eq!(
        after_legend.matches("fill=\"#c81e28\"/>").count(),
        2,
        "only measured bars are drawn"
    );
}

#[test]
fn chart_png_line_and_bar_round_trip_with_schema_metadata() {
    let line = ChartSpec::new(
        "cpu <&>",
        ChartKind::Line,
        320,
        180,
        vec![series(vec![
            ChartPoint::observed(1_000, 10.0),
            ChartPoint::observed(2_000, 20.0),
            ChartPoint::observed(3_000, 30.0),
        ])],
    );
    let png = encode_chart_png(&line).expect("line png");
    assert_eq!(png, encode_chart_png(&line).expect("deterministic"));
    let decoded = parse_png(&png);
    assert_eq!((decoded.width, decoded.height), (320, 180));
    assert_eq!(
        decoded.chunk_types.first().map(String::as_str),
        Some("IHDR")
    );
    assert_eq!(decoded.chunk_types.last().map(String::as_str), Some("IEND"));
    assert!(decoded.chunk_types.iter().any(|kind| kind == "IDAT"));
    assert_eq!(
        decoded.text,
        vec![
            (
                "TaskForest-Schema".to_owned(),
                CHART_PNG_SCHEMA_ID.to_owned()
            ),
            (
                "TaskForest-Schema-Version".to_owned(),
                STRUCTURED_EXPORT_SCHEMA_VERSION.to_string()
            ),
        ]
    );
    assert_eq!(pixel_at(&decoded, 0, 0), [255, 255, 255]);
    assert_eq!(
        pixel_at(&decoded, decoded.width - 1, decoded.height - 1),
        [255, 255, 255]
    );
    let red_pixels = decoded
        .pixels
        .iter()
        .filter(|pixel| **pixel == [200, 30, 40])
        .count();
    assert!(red_pixels > 0, "line series pixels must be drawn");

    let gapped = ChartSpec::new(
        "cpu",
        ChartKind::Line,
        320,
        180,
        vec![series(vec![
            ChartPoint::observed(1_000, 10.0),
            ChartPoint::missing(2_000),
            ChartPoint::observed(3_000, 30.0),
        ])],
    );
    let gapped_decoded = parse_png(&encode_chart_png(&gapped).expect("gapped png"));
    let gapped_red = gapped_decoded
        .pixels
        .iter()
        .filter(|pixel| **pixel == [200, 30, 40])
        .count();
    assert!(gapped_red > 0, "isolated observed points still draw");
    assert!(
        gapped_red < red_pixels,
        "a missing gap must not draw a connecting line"
    );

    let bar = ChartSpec::new(
        "bars",
        ChartKind::Bar,
        320,
        180,
        vec![series(vec![
            ChartPoint::observed(1_000, 20.0),
            ChartPoint::missing(2_000),
            ChartPoint::observed(3_000, 40.0),
        ])],
    );
    let bar_decoded = parse_png(&encode_chart_png(&bar).expect("bar png"));
    let bar_red = bar_decoded
        .pixels
        .iter()
        .filter(|pixel| **pixel == [200, 30, 40])
        .count();
    assert!(bar_red > 0, "measured bars must be drawn");
    assert_eq!(bar_decoded.width, 320);
}

#[test]
fn chart_png_all_missing_series_draws_no_fake_zero_data() {
    let spec = ChartSpec::new(
        "missing",
        ChartKind::Line,
        240,
        120,
        vec![series(vec![
            ChartPoint::missing(1_000),
            ChartPoint::missing(2_000),
            ChartPoint::missing(3_000),
        ])],
    );
    let decoded = parse_png(&encode_chart_png(&spec).expect("missing png"));
    let red_pixels = decoded
        .pixels
        .iter()
        .filter(|pixel| **pixel == [200, 30, 40])
        .count();
    assert_eq!(red_pixels, 0);
    let svg = encode_chart_svg(&spec).expect("missing svg");
    let after_legend = svg.split("</g>").nth(1).unwrap_or_default();
    assert!(!after_legend.contains("#c81e28"));
}

#[test]
fn chart_validation_rejects_invalid_inputs_with_typed_errors() {
    let valid_points = vec![ChartPoint::observed(1_000, 1.0)];
    let bad_dimensions = ChartSpec::new(
        "t",
        ChartKind::Line,
        63,
        64,
        vec![series(valid_points.clone())],
    );
    assert!(matches!(
        encode_chart_svg(&bad_dimensions),
        Err(StructuredExportError::InvalidChartDimensions { .. })
    ));
    let too_many_pixels = ChartSpec::new(
        "t",
        ChartKind::Line,
        4096,
        4096,
        vec![series(valid_points.clone())],
    );
    assert!(matches!(
        encode_chart_png(&too_many_pixels),
        Err(StructuredExportError::InvalidChartDimensions { .. })
    ));
    let no_series = ChartSpec::new("t", ChartKind::Line, 100, 100, vec![]);
    assert!(matches!(
        encode_chart_svg(&no_series),
        Err(StructuredExportError::NoChartSeries)
    ));
    let empty_series = ChartSpec::new("t", ChartKind::Line, 100, 100, vec![series(vec![])]);
    assert!(matches!(
        encode_chart_svg(&empty_series),
        Err(StructuredExportError::EmptyChartSeries { series: 0 })
    ));

    let too_many_series = ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        (0..=MAX_CHART_SERIES)
            .map(|_| series(valid_points.clone()))
            .collect(),
    );
    assert!(matches!(
        encode_chart_svg(&too_many_series),
        Err(StructuredExportError::TooManyChartSeries { .. })
    ));
    let too_many_points = ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        vec![series(
            (0..=MAX_CHART_POINTS_PER_SERIES)
                .map(|index| ChartPoint::observed(index as u64, 1.0))
                .collect(),
        )],
    );
    assert!(matches!(
        encode_chart_svg(&too_many_points),
        Err(StructuredExportError::TooManyChartPointsPerSeries { .. })
    ));

    let long_title = {
        let mut value = "a".repeat(MAX_CHART_LABEL_CHARS);
        value.push('x');
        value
    };
    let title_error = encode_chart_svg(&ChartSpec::new(
        long_title,
        ChartKind::Line,
        100,
        100,
        vec![series(valid_points.clone())],
    ))
    .expect_err("long title");
    assert!(matches!(
        title_error,
        StructuredExportError::ChartLabelTooLong {
            role: ChartLabelRole::Title,
            series: None,
            ..
        }
    ));
    let long_series_label = {
        let mut value = "a".repeat(MAX_CHART_LABEL_CHARS);
        value.push('x');
        value
    };
    let label_error = encode_chart_svg(&ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        vec![ChartSeries::new(
            long_series_label,
            RED,
            valid_points.clone(),
        )],
    ))
    .expect_err("long series label");
    let label_code = label_error.stable_code();
    assert!(matches!(
        label_error,
        StructuredExportError::ChartLabelTooLong {
            role: ChartLabelRole::Series,
            series: Some(0),
            ..
        }
    ));
    let control_error = encode_chart_svg(&ChartSpec::new(
        "bad\nlabel",
        ChartKind::Line,
        100,
        100,
        vec![series(valid_points.clone())],
    ))
    .expect_err("control label");
    let control_code = control_error.stable_code();
    assert!(matches!(
        control_error,
        StructuredExportError::ChartLabelControlCharacter {
            role: ChartLabelRole::Title,
            series: None
        }
    ));

    let non_finite = ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        vec![series(vec![ChartPoint::observed(1_000, f64::NAN)])],
    );
    assert!(matches!(
        encode_chart_svg(&non_finite),
        Err(StructuredExportError::NonFiniteChartValue {
            series: 0,
            index: 0
        })
    ));
    let backwards = ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        vec![series(vec![
            ChartPoint::observed(2_000, 1.0),
            ChartPoint::observed(1_000, 2.0),
        ])],
    );
    assert!(matches!(
        encode_chart_svg(&backwards),
        Err(StructuredExportError::NonMonotonicChartTimestamps {
            series: 0,
            index: 1
        })
    ));
    let overflow = ChartSpec::new(
        "t",
        ChartKind::Line,
        100,
        100,
        vec![series(vec![
            ChartPoint::observed(0, f64::MAX),
            ChartPoint::observed(1, f64::MIN),
        ])],
    );
    assert!(matches!(
        encode_chart_svg(&overflow),
        Err(StructuredExportError::ChartValueRangeOverflow)
    ));

    assert_eq!(label_code, "chart_label_too_long");
    assert_eq!(control_code, "chart_label_control_character");
    assert_eq!(
        StructuredExportError::NoChartSeries.stable_code(),
        "no_chart_series"
    );
    assert!(!label_code.is_empty());
    assert_eq!(ChartLabelRole::Title.code(), "title");
    assert_eq!(ChartLabelRole::Series.code(), "series");
}
