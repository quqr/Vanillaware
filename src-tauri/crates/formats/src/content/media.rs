use super::base::{
    fold_bits, hsv, push_bits, put, ColorMap, GrayMap, Projection, Section, Series, MAX_BIT_COLUMNS,
};
use crate::document::rdr;

pub(crate) fn nnd(bytes: &[u8]) -> Projection {
    let words = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let units = (words / 3).min(200_000);
    let mut out = Projection::new("NodeNetwork");
    out.note = Some(format!(
        "{units} triples; the third word expands to 32 bits, the second is a numeric series"
    ));

    let mut head = Vec::new();
    for index in 0..6 {
        head.push(vec![
            format!("+{:#04x}", 0x04 + index * 4),
            rdr::u32_at(bytes, 0x04 + index * 4)
                .unwrap_or(0)
                .to_string(),
        ]);
    }
    out.sections
        .push(Section::new("Header", &["offset", "value"], head, 6));

    let mut values = Vec::with_capacity(units * 32);
    let mut series = Vec::with_capacity(units);
    for index in 0..units {
        let at = 0x18 + index * 12;
        let third = rdr::u32_at(bytes, at + 8).unwrap_or(0) as u64;
        push_bits(&mut values, third, 32);
        series.push(rdr::f32_at(bytes, at + 4).unwrap_or(0.0));
    }
    let (values, columns, bits) = fold_bits(&values, 32, MAX_BIT_COLUMNS);
    out.bitmap = Some(GrayMap {
        width: columns as u32,
        height: bits as u32,
        values,
        legend: format!(
            "x = {columns} segments over {units} triples, y = third word bit 31 (top) .. 0 (bottom); white means the bit was set in that segment"
        ),
    });
    out.series = Some(Series {
        label: "second word".to_string(),
        points: series,
        note: Some("by group index; float in 0..128".to_string()),
    });

    let names = nnd_tail_names(bytes, 0x18 + words * 4);
    if !names.is_empty() {
        let rows: Vec<Vec<String>> = names
            .iter()
            .enumerate()
            .map(|(index, name)| vec![index.to_string(), name.clone()])
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Trailing place names",
            &["#", "name"],
            rows,
            total,
        ));
    }
    out
}

fn nnd_tail_names(bytes: &[u8], from: usize) -> Vec<String> {
    if from >= bytes.len() {
        return Vec::new();
    }
    let tail = &bytes[from..];
    let limit = tail.len().min(8 * 1024) / 4 * 4;
    let mut best: Vec<String> = Vec::new();
    for start in (0..limit).step_by(4) {
        let mut names = Vec::new();
        let mut cursor = start;
        while cursor + 64 <= tail.len() {
            let slot = &tail[cursor..cursor + 64];
            let end = slot.iter().position(|value| *value == 0).unwrap_or(64);
            if end == 0 || slot[end..].iter().any(|value| *value != 0) {
                break;
            }
            match std::str::from_utf8(&slot[..end]) {
                Ok(text) if !text.is_empty() && !text.chars().any(|ch| ch.is_control()) => {
                    names.push(text.to_string());
                }
                _ => break,
            }
            cursor += 64;
        }
        if names.len() > best.len() {
            best = names;
        }
    }
    best.truncate(256);
    best
}

fn chunk_hue(magic: &[u8]) -> f32 {
    if magic == b"HEAD" {
        205.0
    } else if magic == b"RESL" {
        145.0
    } else if magic == b"CTLG" {
        45.0
    } else if magic == b"SCNL" {
        320.0
    } else {
        let mut hash = 0u32;
        for byte in magic {
            hash = hash.wrapping_mul(131).wrapping_add(*byte as u32);
        }
        (hash % 360) as f32
    }
}

/// A package is a flat run of chunks, so a proportional bar answers the first
/// question a reader has - what is in this file and how big is each part -
/// without decoding anything.
fn fsb_layout(blocks: &[(&[u8], usize, usize)], total: usize) -> Option<ColorMap> {
    const WIDTH: usize = 720;
    const HEIGHT: usize = 40;
    if blocks.is_empty() || total == 0 {
        return None;
    }
    let mut rgba = vec![0u8; WIDTH * HEIGHT * 4];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[12, 14, 20, 255]);
    }
    for (magic, at, size) in blocks {
        let at = *at;
        let size = *size;
        let x0 = (at * WIDTH / total).min(WIDTH - 1);
        let x1 = (((at + size) * WIDTH / total).max(x0 + 1)).min(WIDTH);
        let hue = chunk_hue(magic);
        let body = hsv(hue, 0.55, 0.58);
        let cap = hsv(hue, 0.40, 0.98);
        for x in x0..x1 {
            for y in 2..HEIGHT - 2 {
                put(
                    &mut rgba,
                    (y * WIDTH + x) * 4,
                    if y < 11 { cap } else { body },
                );
            }
        }
    }
    Some(ColorMap {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        rgba,
        legend: format!(
            "File layout, left to right: {} chunks over {} bytes, width proportional to chunk size. Hue = chunk type (HEAD / RESL / CTLG / SCNL, everything else by magic hash), the pale cap is the top of each chunk. Seams mark where one chunk ends.",
            blocks.len(),
            total
        ),
    })
}

pub(crate) fn fsb(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("FSB scene package");

    let mut blocks: Vec<(&[u8], usize, usize)> = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let magic = &bytes[pos..pos + 4];
        let size = rdr::u32_at(bytes, pos + 4).unwrap_or(0) as usize;
        if size < 8 || pos + size > bytes.len() {
            break;
        }
        blocks.push((magic, pos, size));
        pos += size;
    }
    out.note = Some(format!(
        "{} chunks, stopped at {pos} of {} bytes",
        blocks.len(),
        bytes.len()
    ));

    let mut table = Vec::new();
    let mut resources: Vec<String> = Vec::new();
    let mut catalog: Vec<Vec<String>> = Vec::new();
    let mut scene_note = String::new();

    for (magic, at, size) in &blocks {
        let body = at + 8;
        let end = at + size;
        let detail = match *magic {
            b"HEAD" => {
                let version = rdr::u32_at(bytes, body).unwrap_or(0);
                let scale = rdr::f32_at(bytes, body + 4).unwrap_or(0.0);
                format!("version {version:#04x} / constant {scale:.3}")
            }
            b"RESL" => {
                let count = rdr::u32_at(bytes, body).unwrap_or(0) as usize;
                let mut cursor = body + 4;
                for _ in 0..count.min(256) {
                    let Some(len) = rdr::u32_at(bytes, cursor) else {
                        break;
                    };
                    let len = len as usize;
                    if len == 0 || cursor + 4 + len > end {
                        break;
                    }
                    let raw = &bytes[cursor + 4..cursor + 4 + len];
                    let text = raw.split(|value| *value == 0).next().unwrap_or(&[]);
                    resources.push(String::from_utf8_lossy(text).to_string());
                    cursor += 4 + len;
                }
                format!("{count} resources")
            }
            b"CTLG" => {
                let count = rdr::u32_at(bytes, body).unwrap_or(0) as usize;
                for index in 0..count.min(512) {
                    let row = body + 4 + index * 16;
                    if row + 16 > end {
                        break;
                    }
                    catalog.push(vec![
                        index.to_string(),
                        rdr::u32_at(bytes, row).unwrap_or(0).to_string(),
                        rdr::u32_at(bytes, row + 4).unwrap_or(0).to_string(),
                        rdr::u32_at(bytes, row + 8).unwrap_or(0).to_string(),
                        rdr::u32_at(bytes, row + 12).unwrap_or(0).to_string(),
                    ]);
                }
                format!("{count} entries")
            }
            b"SCNL" => {
                let count = rdr::u32_at(bytes, body).unwrap_or(0);
                let stride = rdr::u32_at(bytes, body + 4).unwrap_or(0);
                scene_note = format!(
                    "{} segments × {stride} bytes; first segment {}",
                    count,
                    rdr::c_string(&bytes[(body + 8).min(end)..(body + 72).min(end)])
                );
                scene_note.clone()
            }
            _ => format!("{} B", size - 8),
        };
        table.push(vec![
            rdr::ascii(magic),
            format!("{at:#x}"),
            size.to_string(),
            detail,
        ]);
    }

    out.sections.push(Section::new(
        "Chunks",
        &["chunk", "offset", "size", "summary"],
        table,
        blocks.len() as u64,
    ));

    if !resources.is_empty() {
        let rows: Vec<Vec<String>> = resources
            .iter()
            .enumerate()
            .map(|(index, name)| vec![index.to_string(), name.clone()])
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "External resources",
            &["#", "file name"],
            rows,
            total,
        ));
    }

    if !catalog.is_empty() {
        let total = catalog.len() as u64;
        out.sections.push(Section::new(
            "Directories",
            &["#", "field 1", "field 2", "field 3", "index"],
            catalog,
            total,
        ));
    }

    if !scene_note.is_empty() {
        out.sections.push(Section::new(
            "Scene",
            &["item", "value"],
            vec![vec!["note".to_string(), scene_note]],
            1,
        ));
    }
    out.color = fsb_layout(&blocks, bytes.len());
    out
}

pub(crate) fn oeb(bytes: &[u8]) -> Projection {
    use crate::document::oeb;
    let slots = oeb::slots(bytes);
    let resources = oeb::resources(bytes);
    let mut out = Projection::new("OEB character placement");
    out.note = Some(format!(
        "{} placements / {} external resources (.mbs and .ftx pair up)",
        slots.len(),
        resources.len()
    ));

    if !slots.is_empty() {
        let rows: Vec<Vec<String>> = slots
            .iter()
            .map(|slot| {
                vec![
                    slot.caption.clone(),
                    slot.label.clone(),
                    format!("{:.1}", slot.position[0]),
                    format!("{:.1}", slot.position[1]),
                    format!("{:.1}", slot.position[2]),
                    format!("{:.2}", slot.scale[0]),
                ]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Placements",
            &["name", "character", "X", "Y", "Z", "scale"],
            rows,
            total,
        ));

        let min_x = slots.iter().map(|s| s.position[0]).fold(f32::MAX, f32::min);
        let max_x = slots.iter().map(|s| s.position[0]).fold(f32::MIN, f32::max);
        let min_y = slots.iter().map(|s| s.position[1]).fold(f32::MAX, f32::min);
        let max_y = slots.iter().map(|s| s.position[1]).fold(f32::MIN, f32::max);
        let size = 256usize;
        let mut values = vec![0u8; size * size];
        for slot in &slots {
            let x = scale(slot.position[0], min_x, max_x, size);
            let y = scale(slot.position[1], min_y, max_y, size);
            for (dx, dy) in [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let px = (x as i32 + dx).clamp(0, size as i32 - 1) as usize;
                let py = (y as i32 + dy).clamp(0, size as i32 - 1) as usize;
                values[py * size + px] = 255;
            }
        }
        out.bitmap = Some(GrayMap {
            width: size as u32,
            height: size as u32,
            values,
            legend: format!(
                "top view: x = X ({min_x:.0}..{max_x:.0}), y = Y ({min_y:.0}..{max_y:.0}); white = one character"
            ),
        });
    }

    if !resources.is_empty() {
        let rows: Vec<Vec<String>> = resources
            .iter()
            .enumerate()
            .map(|(index, name)| vec![index.to_string(), name.clone()])
            .collect();
        let total = rows.len() as u64;
        out.sections
            .push(Section::new("Resources", &["#", "path"], rows, total));
    }
    out
}

fn scale(value: f32, low: f32, high: f32, size: usize) -> usize {
    if !value.is_finite() || high <= low {
        return size / 2;
    }
    let ratio = ((value - low) / (high - low)).clamp(0.0, 1.0);
    ((1.0 - ratio) * (size - 1) as f32) as usize
}
