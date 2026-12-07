use super::base::{GrayMap, Projection, Section};
use crate::document::rdr;

pub(crate) fn bst(bytes: &[u8]) -> Projection {
    use crate::document::bst;
    let stage = bst::parse(bytes);
    let mut out = Projection::new("BST battle stage");

    out.note = Some(format!(
        "{} records / {} collision plates / {} terrain blocks",
        stage.records.len(),
        stage.plates.len(),
        stage.quads.len()
    ));

    let head = vec![
        vec![
            "magic".to_string(),
            rdr::ascii(&bytes[..4.min(bytes.len())]),
        ],
        vec![
            "stage counts".to_string(),
            rdr::u32_at(bytes, 0x10).unwrap_or(0).to_string(),
        ],
        vec!["Resources".to_string(), stage.names.join(" / ")],
        vec!["records".to_string(), stage.records.len().to_string()],
        vec![
            "closure".to_string(),
            if stage.unknown_tag.is_none() && stage.end == bytes.len() {
                format!("value stream reached EOF ({:#x})", stage.end)
            } else {
                format!("stopped at {:#x} / {:#x}", stage.end, bytes.len())
            },
        ],
    ];
    out.sections
        .push(Section::new("Header", &["item", "value"], head, 5));

    if !stage.plates.is_empty() {
        let rows: Vec<Vec<String>> = stage
            .plates
            .iter()
            .map(|plate| {
                vec![
                    plate.id.to_string(),
                    format!("{:.1}", plate.position[0]),
                    format!("{:.1}", plate.position[2]),
                    plate.corners.len().to_string(),
                    plate
                        .corners
                        .iter()
                        .map(|value| value.to_string())
                        .collect::<Vec<_>>()
                        .join(" "),
                ]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Collision plates",
            &["id", "X", "Z", "corner count", "corner indices"],
            rows,
            total,
        ));
    }

    if !stage.quads.is_empty() {
        let rows: Vec<Vec<String>> = stage
            .quads
            .iter()
            .map(|quad| {
                vec![
                    quad.name.clone(),
                    format!("({:.0}, {:.0})", quad.corners[0][0], quad.corners[0][2]),
                    format!("({:.0}, {:.0})", quad.corners[1][0], quad.corners[1][2]),
                    format!("({:.0}, {:.0})", quad.corners[2][0], quad.corners[2][2]),
                    format!("({:.0}, {:.0})", quad.corners[3][0], quad.corners[3][2]),
                ]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Terrain blocks",
            &["name", "corner 0", "corner 1", "corner 2", "corner 3"],
            rows,
            total,
        ));
    }

    let mut xs: Vec<f32> = Vec::new();
    let mut zs: Vec<f32> = Vec::new();
    for quad in &stage.quads {
        for corner in quad.corners {
            xs.push(corner[0]);
            zs.push(corner[2]);
        }
    }
    for plate in &stage.plates {
        xs.push(plate.position[0]);
        zs.push(plate.position[2]);
    }
    let finite: Vec<(f32, f32)> = xs
        .iter()
        .copied()
        .zip(zs.iter().copied())
        .filter(|(x, z)| x.is_finite() && z.is_finite())
        .collect();
    if finite.len() >= 4 {
        let min_x = finite.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let max_x = finite.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let min_z = finite.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let max_z = finite.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let size = 448usize;
        let span_x = (max_x - min_x).max(1.0);
        let span_z = (max_z - min_z).max(1.0);
        let project = |x: f32, z: f32| -> (i32, i32) {
            let px = ((x - min_x) / span_x * (size - 1) as f32) as i32;
            let py = ((z - min_z) / span_z * (size - 1) as f32) as i32;
            (px.clamp(0, size as i32 - 1), py.clamp(0, size as i32 - 1))
        };
        let mut values = vec![0u8; size * size];
        let line = |a: (i32, i32), b: (i32, i32), shade: u8, values: &mut Vec<u8>| {
            let steps = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max(1);
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let x = (a.0 as f32 + (b.0 - a.0) as f32 * t).round() as i32;
                let y = (a.1 as f32 + (b.1 - a.1) as f32 * t).round() as i32;
                if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                    let at = y as usize * size + x as usize;
                    values[at] = values[at].max(shade);
                }
            }
        };
        for quad in &stage.quads {
            let points: Vec<(i32, i32)> = quad
                .corners
                .iter()
                .map(|corner| project(corner[0], corner[2]))
                .collect();
            for index in 0..4 {
                line(points[index], points[(index + 1) % 4], 190, &mut values);
            }
        }
        for plate in &stage.plates {
            let (px, py) = project(plate.position[0], plate.position[2]);
            for (dx, dy) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let x = px + dx;
                let y = py + dy;
                if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
                    values[y as usize * size + x as usize] = 255;
                }
            }
        }
        out.bitmap = Some(GrayMap {
            width: size as u32,
            height: size as u32,
            values,
            legend: format!(
                "top view (x = X {min_x:.0}..{max_x:.0}, y = Z {min_z:.0}..{max_z:.0}); grey = terrain outline, white = plate centre"
            ),
        });
    }
    out
}

pub(crate) fn acf(bytes: &[u8]) -> Projection {
    use crate::document::utf;
    let mut out = Projection::new("ACF config tables");
    let tables = utf::scan_tables(bytes);
    out.note = Some(format!("{} @UTF tables", tables.len()));
    for (index, table) in tables.iter().take(6).enumerate() {
        let columns: Vec<String> = table
            .columns
            .iter()
            .take(12)
            .map(|column| column.name.clone())
            .collect();
        let mut rows = Vec::new();
        for row in 0..table.row_count.min(40) {
            let mut at = table.rows_at() + row * table.row_width;
            let mut cells = Vec::new();
            for column in table.columns.iter().take(12) {
                if !column.row_storage {
                    cells.push(String::new());
                    continue;
                }
                cells.push(utf::cell_text(bytes, table, at, column));
                at += column.size;
            }
            rows.push(cells);
        }
        out.sections.push(Section::new(
            &format!("table {index} @{:#x}", table.at),
            &columns.iter().map(String::as_str).collect::<Vec<_>>(),
            rows,
            table.row_count as u64,
        ));
    }
    out
}

pub(crate) fn scb(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("SCB compendium script");
    let count = rdr::u32_at(bytes, 0).unwrap_or(0) as usize;
    let mut tokens: Vec<String> = Vec::new();
    let mut cursor = 4;
    for _ in 0..count.min(200_000) {
        let Some(len) = rdr::u32_at(bytes, cursor) else {
            break;
        };
        let len = len as usize;
        if len == 0 || cursor + 4 + len > bytes.len() {
            break;
        }
        let raw = &bytes[cursor + 4..cursor + 4 + len];
        let text = raw.split(|value| *value == 0).next().unwrap_or(&[]);
        tokens.push(String::from_utf8_lossy(text).to_string());
        cursor += 4 + len;
    }
    out.note = Some(format!("{count} tokens; braces drive the indentation"));

    let mut lines: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut line = String::new();
    for token in &tokens {
        match token.as_str() {
            "{" => {
                if !line.is_empty() {
                    lines.push(format!("{}{} {{", "  ".repeat(depth), line.trim()));
                    line.clear();
                } else {
                    lines.push(format!("{}{{", "  ".repeat(depth)));
                }
                depth += 1;
            }
            "}" => {
                if !line.is_empty() {
                    lines.push(format!("{}{}", "  ".repeat(depth), line.trim()));
                    line.clear();
                }
                depth = depth.saturating_sub(1);
                lines.push(format!("{}}}", "  ".repeat(depth)));
            }
            ";" => {
                if !line.is_empty() {
                    lines.push(format!("{}{};", "  ".repeat(depth), line.trim()));
                    line.clear();
                }
            }
            other => {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(other);
            }
        }
    }
    if !line.is_empty() {
        lines.push(format!("{}{}", "  ".repeat(depth), line.trim()));
    }
    out.text = Some(lines);
    out
}

pub(crate) fn inc(bytes: &[u8]) -> Projection {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<String> = text.lines().take(20_000).map(str::to_string).collect();
    let mut out = Projection::new("INC enum table");
    out.note = Some(format!("{} lines", text.lines().count()));
    out.text = Some(lines);
    out
}

pub(crate) fn ctb(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("CTB battle icon animation");
    out.note = Some("0x58 header + 7 sections (clip records + 6 fixed-size blocks)".to_string());
    let strides = [0x58usize, 0x20, 0x0c, 0x18, 0x04, 0x01, 0x0c];
    let mut summary = Vec::new();
    let mut cursor = 0x58;
    for (index, stride) in strides.iter().enumerate() {
        if cursor + stride > bytes.len() {
            break;
        }
        let mut count = 0usize;
        while cursor + stride <= bytes.len() && count < 4096 {
            cursor += stride;
            count += 1;
            if index == 0 {
                break;
            }
        }
        summary.push(vec![
            index.to_string(),
            format!("{stride:#x}"),
            count.to_string(),
            format!("{:#x}", cursor),
        ]);
    }
    out.sections.push(Section::new(
        "Sections",
        &["#", "stride", "count", "end offset"],
        summary,
        7,
    ));
    let rows = record_rows(bytes, 0x58, 0x58, 200, 8);
    out.sections
        .push(Section::new("Sample", &["#", "u32 ×4", "f32 ×4"], rows, 32));
    out
}

fn record_rows(
    bytes: &[u8],
    start: usize,
    stride: usize,
    count: usize,
    limit: usize,
) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for index in 0..count.min(limit) {
        let at = start + index * stride;
        if at + stride > bytes.len() {
            break;
        }
        let mut ints = String::new();
        for word in 0..6 {
            ints.push_str(&format!(
                "{:>10} ",
                rdr::u32_at(bytes, at + word * 4).unwrap_or(0)
            ));
        }
        let mut floats = String::new();
        for word in 0..6 {
            let value = rdr::f32_at(bytes, at + word * 4).unwrap_or(0.0);
            if value.is_finite() && value.abs() < 1.0e6 {
                floats.push_str(&format!("{value:>10.3} "));
            } else {
                floats.push_str(&format!("{:>10} ", "—"));
            }
        }
        rows.push(vec![
            index.to_string(),
            ints.trim_end().to_string(),
            floats.trim_end().to_string(),
        ]);
    }
    rows
}
