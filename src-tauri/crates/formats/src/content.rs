use std::collections::BTreeMap;

use super::document::rdr;

const MAX_BIT_COLUMNS: usize = 768;

pub struct Section {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total: u64,
}

impl Section {
    pub(crate) fn new(title: &str, columns: &[&str], rows: Vec<Vec<String>>, total: u64) -> Self {
        Self {
            title: title.to_string(),
            columns: columns.iter().map(|value| value.to_string()).collect(),
            rows,
            total,
        }
    }
}

fn fold_bits(values: &[u8], width: usize, max_columns: usize) -> (Vec<u8>, usize, usize) {
    let rows = values.len() / width.max(1);
    if rows == 0 {
        return (Vec::new(), width, 0);
    }
    let step = rows.div_ceil(max_columns).max(1);
    let columns = rows.div_ceil(step);
    let mut out = vec![0u8; columns * width];
    for row in 0..rows {
        let column = row / step;
        let source = row * width;
        for bit in 0..width {
            out[bit * columns + column] |= values[source + bit];
        }
    }
    (out, columns, width)
}

pub struct GrayMap {
    pub width: u32,
    pub height: u32,
    pub values: Vec<u8>,
    pub legend: String,
}

pub struct Series {
    pub label: String,
    pub points: Vec<f32>,
    pub note: Option<String>,
}

pub struct ColorMap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub legend: String,
}

pub struct Projection {
    pub title: String,
    pub note: Option<String>,
    pub sections: Vec<Section>,
    pub bitmap: Option<GrayMap>,
    pub color: Option<ColorMap>,
    pub series: Option<Series>,
    pub text: Option<Vec<String>>,
}

impl Projection {
    pub(crate) fn new(title: &str) -> Self {
        Self {
            title: title.to_string(),
            note: None,
            sections: Vec::new(),
            bitmap: None,
            color: None,
            series: None,
            text: None,
        }
    }
}

pub fn project(bytes: &[u8], ext: &str) -> Option<Projection> {
    match ext {
        "drg" => Some(drg(bytes)),
        "vs2" => Some(vs2(bytes)),
        "nnd" => Some(nnd(bytes)),
        "ucb" => Some(ucb(bytes)),
        "scb" => Some(scb(bytes)),
        "inc" => Some(inc(bytes)),
        "mpd" => Some(mpd(bytes)),
        "ctb" => Some(ctb(bytes)),
        "fsb" => Some(fsb(bytes)),
        "acf" => Some(acf(bytes)),
        "ufb" => Some(ufb(bytes)),
        "oeb" => Some(oeb(bytes)),
        "orb" => Some(orb(bytes)),
        "bst" => Some(bst(bytes)),
        "otm" => Some(otm(bytes)),
        "gsb" => Some(gsb(bytes)),
        "bin" => Some(bin(bytes)),
        _ => None,
    }
}

pub(crate) fn hsv(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let sector = (hue.rem_euclid(360.0)) / 60.0;
    let chroma = value * saturation;
    let second = chroma * (1.0 - ((sector % 2.0) - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = value - chroma;
    let scale = |channel: f32| (((channel + base) * 255.0).clamp(0.0, 255.0)) as u8;
    [scale(red), scale(green), scale(blue)]
}

pub(crate) fn area_hue(id: u32) -> f32 {
    (id as f32 * 137.508).rem_euclid(360.0)
}

pub(crate) fn class_hue(id: u32) -> f32 {
    (id as f32 * 137.508 + 90.0).rem_euclid(360.0)
}

fn put(rgba: &mut [u8], at: usize, color: [u8; 3]) {
    rgba[at] = color[0];
    rgba[at + 1] = color[1];
    rgba[at + 2] = color[2];
    rgba[at + 3] = 255;
}

fn push_bits(values: &mut Vec<u8>, word: u64, width: u32) {
    for bit in 0..width {
        let on = (word >> (width - 1 - bit)) & 1 == 1;
        values.push(if on { 255 } else { 0 });
    }
}

fn drg(bytes: &[u8]) -> Projection {
    let db_count = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let cmd_count = rdr::u32_at(bytes, 8).unwrap_or(0) as usize;
    let mut out = Projection::new("DbReg debug parameter registry");
    out.note = Some(format!("{db_count} databases / {cmd_count} commands"));

    let mut rows = Vec::new();
    for index in 0..db_count.min(200) {
        let at = 0x38 + index * 0x90;
        if at + 0x90 > bytes.len() {
            break;
        }
        rows.push(vec![
            index.to_string(),
            rdr::c_string(&bytes[at..at + 64]),
            rdr::c_string(&bytes[at + 64..at + 96]),
            rdr::utf8_string(&bytes[at + 96..at + 128]),
            format!(
                "{} {} {} {}",
                rdr::u32_at(bytes, at + 0x80).unwrap_or(0),
                rdr::u32_at(bytes, at + 0x84).unwrap_or(0),
                rdr::u32_at(bytes, at + 0x88).unwrap_or(0),
                rdr::u32_at(bytes, at + 0x8c).unwrap_or(0)
            ),
        ]);
    }
    if !rows.is_empty() {
        out.sections.push(Section::new(
            "Databases",
            &["#", "raw path", "name", "label", "u32 ×4"],
            rows,
            db_count as u64,
        ));
    }

    let cmd_at = rdr::u32_at(bytes, 0x18).unwrap_or(0) as usize;
    if cmd_count > 0 && cmd_at > 0 {
        let start = cmd_at + 0x10;
        let mut rows = Vec::new();
        for index in 0..cmd_count.min(2000) {
            let at = start + index * 0xD0;
            if at + 0x40 >= bytes.len() {
                break;
            }
            let label_end = (at + 0xD0).min(bytes.len());
            rows.push(vec![
                index.to_string(),
                rdr::c_string(&bytes[at..at + 64]),
                rdr::utf8_string(&bytes[(at + 64).min(label_end)..label_end]),
            ]);
        }
        out.sections.push(Section::new(
            "Commands",
            &["#", "command", "description"],
            rows,
            cmd_count as u64,
        ));
    } else if bytes.len() > 0x38 {
        let count = (bytes.len() - 0x38) / 4;
        let points: Vec<f32> = (0..count.min(4096))
            .filter_map(|index| rdr::f32_at(bytes, 0x38 + index * 4))
            .filter(|value| value.is_finite())
            .collect();
        out.note = Some(format!(
            "no database or command records; body is {count} f32 values"
        ));
        out.series = Some(Series {
            label: "f32 values".to_string(),
            points,
            note: Some("file order".to_string()),
        });
    }
    out
}

fn vs2(bytes: &[u8]) -> Projection {
    let count = rdr::u32_at(bytes, 0).unwrap_or(0) as usize;
    let mut out = Projection::new("VoiceSpeak voice table");
    let ids_at = 0x10;
    let mask_at = ids_at + count * 4;
    let expected = mask_at + count * 8;
    out.note = Some(format!(
        "{count} entries; 16 + {count}×4 + {count}×8 = {expected} (file {})",
        bytes.len()
    ));

    let mut rows = Vec::new();
    let mut values = Vec::with_capacity(count.min(20_000) * 64);
    for index in 0..count {
        let id = rdr::u32_at(bytes, ids_at + index * 4).unwrap_or(0);
        let mask = rdr::u64_at(bytes, mask_at + index * 8).unwrap_or(0);
        if values.len() < 20_000 * 64 {
            push_bits(&mut values, mask, 64);
        }
        if index < 200 {
            rows.push(vec![
                index.to_string(),
                id.to_string(),
                format!("{mask:016x}"),
                mask.count_ones().to_string(),
            ]);
        }
    }
    out.sections.push(Section::new(
        "Entries",
        &["#", "voice id", "flags", "bits set"],
        rows,
        count as u64,
    ));
    let (values, columns, bits) = fold_bits(&values, 64, MAX_BIT_COLUMNS);
    out.bitmap = Some(GrayMap {
        width: columns as u32,
        height: bits as u32,
        values,
        legend: format!(
            "x = {columns} segments over {count} entries, y = flag bit 63 (top) .. 0 (bottom); white means the bit was set in that segment"
        ),
    });
    out
}

fn nnd(bytes: &[u8]) -> Projection {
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

fn fsb(bytes: &[u8]) -> Projection {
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

fn oeb(bytes: &[u8]) -> Projection {
    use super::document::oeb;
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

/// OTM is a 0x78 byte header plus a payload: `magic "OTBM"`, `+0x04` payload
/// size, `+0x08` header size (always 0x78), a 64 byte resource name at `+0x10`
/// and a handful of `u16` fields at `+0x54`. The name points at the `.mbs` or
/// `.fsb` the object is built from, so the projection leads with it.
fn otm(bytes: &[u8]) -> Projection {
    let size = bytes.len();
    let payload = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let header = rdr::u32_at(bytes, 8).unwrap_or(0) as usize;

    let name_bytes = bytes.get(0x10..0x50).unwrap_or(&[]);
    let end = name_bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name_bytes.len());
    let name = String::from_utf8_lossy(&name_bytes[..end])
        .trim()
        .to_string();

    let mut out = Projection::new("OTM object template");
    out.note = Some(format!(
        "{} / header {header:#x} / payload {payload} B / file {size} B",
        if name.is_empty() { "unnamed" } else { &name }
    ));

    let mut head = Vec::new();
    for offset in [0x00usize, 0x04, 0x08, 0x0c] {
        let value = rdr::u32_at(bytes, offset).unwrap_or(0);
        head.push(vec![
            format!("+{offset:#04x}"),
            format!("0x{value:08x}"),
            value.to_string(),
        ]);
    }
    let magic = bytes
        .get(..4)
        .map(|raw| String::from_utf8_lossy(raw).to_string())
        .unwrap_or_default();
    head.push(vec!["magic".to_string(), magic, String::new()]);
    out.sections
        .push(Section::new("Header", &["offset", "value", "dec"], head, 5));

    let params: Vec<Vec<String>> = (0..(0x78usize.saturating_sub(0x54)) / 2)
        .map(|index| {
            let at = 0x54 + index * 2;
            let value = rdr::u16_at(bytes, at).unwrap_or(0);
            vec![format!("+{at:#04x}"), value.to_string()]
        })
        .collect();
    let total = params.len() as u64;
    out.sections.push(Section::new(
        "Parameters",
        &["offset", "u16"],
        params,
        total,
    ));

    let start = header.max(0x78);
    let body = bytes.get(start..).unwrap_or(&[]);
    let words = body.len() / 4;
    let rows: Vec<Vec<String>> = (0..words)
        .map(|index| {
            let value = rdr::u32_at(body, index * 4).unwrap_or(0);
            let float = rdr::f32_at(body, index * 4).unwrap_or(0.0);
            vec![
                index.to_string(),
                format!("0x{value:08x}"),
                value.to_string(),
                if float.is_finite() {
                    format!("{float:.3}")
                } else {
                    "-".to_string()
                },
            ]
        })
        .collect();
    let total = rows.len() as u64;
    out.sections.push(Section::new(
        "Payload",
        &["#", "hex", "u32", "f32"],
        rows,
        total,
    ));
    out
}

/// GSB is the bytecode GrimGrimoire runs its drama scenes with: a 0x20 byte
/// header, then `[u32 opcode][args]` with strings inline. The interpreter
/// (`FUN_7100012e34`) only names its control-flow ops, so the readable part is
/// not the opcode stream but the cast and the assets the script names, plus
/// where the flow branches. The view is ordered that way.
fn gsb(bytes: &[u8]) -> Projection {
    use super::document::gsb as bytecode;

    let mut out = Projection::new("GSB script");
    if bytes.len() < 0x20 {
        out.note = Some("shorter than the 0x20 byte header".into());
        return out;
    }

    let program = bytecode::decode_stream(bytes);
    let (stored, computed) = bytecode::crc_status(bytes);
    out.note = Some(format!(
        "GrimGrimoire drama bytecode / version {:#04x} / {} steps / {} strings / {} B of code{}",
        rdr::u32_at(bytes, 0).unwrap_or(0) & 0xff,
        program.len(),
        program.strings.len(),
        bytes.len() - 0x20,
        match &program.error {
            Some(error) => format!(" / stopped: {error}"),
            None => String::new(),
        }
    ));

    let steps: BTreeMap<usize, usize> = program
        .instructions
        .iter()
        .enumerate()
        .map(|(index, instr)| (instr.at, index))
        .collect();

    let mut named: Vec<Vec<String>> = Vec::new();
    let mut files = 0usize;
    for instr in &program.instructions {
        for text in &instr.strings {
            let role = bytecode::asset_role(text);
            if role.is_some() {
                files += 1;
            }
            named.push(vec![
                format!("{:#06x}", instr.at),
                role.unwrap_or("-").to_string(),
                text.clone(),
            ]);
        }
    }
    let total = named.len() as u64;
    named.truncate(400);
    out.sections.push(Section::new(
        "Script",
        &["at", "role", "text"],
        named,
        total,
    ));

    let mut flow: Vec<Vec<String>> = Vec::new();
    for instr in &program.instructions {
        if !bytecode::is_control(instr.op) {
            continue;
        }
        let mut target = String::new();
        if matches!(instr.op, 0x8002 | 0x8003 | 0x802b) {
            if let Some(raw) = rdr::u32_at(bytes, instr.at + 4) {
                // The operand counts from the start of the code, 0x20: every one
                // of the 780 jumps in the corpus lands on a step with this base.
                let at = 0x20 + raw as usize;
                target = match steps.get(&at) {
                    Some(index) => format!("@{at:#06x} step {index}"),
                    None if (0x20..bytes.len()).contains(&at) => format!("@{at:#06x} (no step)"),
                    None => format!("{raw}"),
                };
            }
        }
        if target.is_empty() {
            target = instr.strings.join(" ");
        }
        flow.push(vec![format!("{:#06x}", instr.at), instr.label(), target]);
    }
    let total = flow.len() as u64;
    flow.truncate(400);
    out.sections
        .push(Section::new("Flow", &["at", "op", "target"], flow, total));

    let mut code: Vec<Vec<String>> = Vec::new();
    for instr in program.instructions.iter().take(400) {
        let op = match bytecode::mnemonic(instr.op) {
            "" => format!("{:#06x}", instr.op),
            value => format!("{value} {:#06x}", instr.op),
        };
        code.push(vec![
            format!("{:#06x}", instr.at),
            op,
            instr.args.join(", "),
        ]);
    }
    let total = program.len() as u64;
    out.sections
        .push(Section::new("Code", &["at", "op", "args"], code, total));

    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for instr in &program.instructions {
        *counts.entry(instr.op).or_insert(0) += 1;
    }
    let mut ordered: Vec<(u32, usize)> = counts.into_iter().collect();
    ordered.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let tally: Vec<Vec<String>> = ordered
        .iter()
        .take(24)
        .map(|(op, count)| {
            vec![
                format!("{op:#06x}"),
                match bytecode::mnemonic(*op) {
                    "" => "-".to_string(),
                    value => value.to_string(),
                },
                count.to_string(),
            ]
        })
        .collect();
    let total = ordered.len() as u64;
    out.sections.push(Section::new(
        "Opcodes",
        &["opcode", "name", "count"],
        tally,
        total,
    ));

    let head = vec![
        vec![
            "version".to_string(),
            format!("{:#04x}", rdr::u32_at(bytes, 0).unwrap_or(0) & 0xff),
        ],
        vec![
            "crc".to_string(),
            format!(
                "{stored:08x} ({})",
                if stored == computed { "ok" } else { "mismatch" }
            ),
        ],
        vec![
            "code".to_string(),
            format!("{} B from 0x20", bytes.len() - 0x20),
        ],
        vec!["steps".to_string(), program.len().to_string()],
        vec![
            "strings".to_string(),
            format!("{} ({files} name a file)", program.strings.len()),
        ],
    ];
    out.sections
        .push(Section::new("Header", &["field", "value"], head, 5));

    // Simulation: the same interpreter semantics transcribed from
    // FUN_7100012e34, run with engine values simulated as 0. Shows how far a
    // deterministic read of the script gets and where it needs the engine.
    let trace = super::document::gsb_vm::run(bytes, 20_000);
    let mut run_rows: Vec<Vec<String>> = trace
        .events
        .iter()
        .enumerate()
        .map(|(index, event)| {
            vec![
                index.to_string(),
                event.kind().to_string(),
                format!("{:#06x}", event.at()),
                event.label(),
                event.note(),
            ]
        })
        .collect();
    let run_total = run_rows.len() as u64;
    run_rows.truncate(300);
    out.sections.push(Section::new(
        "Run",
        &["#", "kind", "at", "op", "note"],
        run_rows,
        run_total,
    ));

    let mut state = vec![
        vec!["steps".to_string(), trace.steps.to_string()],
        vec!["halted".to_string(), trace.halted.to_string()],
        vec![
            "stopped".to_string(),
            trace.stopped.clone().unwrap_or_else(|| "-".into()),
        ],
        vec!["prev".to_string(), format!("{:.4}", trace.prev)],
        vec!["acc".to_string(), format!("{:.4}", trace.acc)],
        vec!["cond".to_string(), trace.cond.to_string()],
        vec!["saved".to_string(), trace.saved.to_string()],
    ];
    for (key, value) in &trace.vars {
        state.push(vec![format!("var[{key}]"), value.to_string()]);
    }
    let state_total = state.len() as u64;
    out.sections.push(Section::new(
        "State",
        &["field", "value"],
        state,
        state_total,
    ));

    out
}

/// BIN is a bare data table: BookList / ShotList / GalleryList / MissionList /
/// NoteList / SubtitleList / BranchParam / DramaText. Every one is a run of
/// fixed-stride records whose stride differs per table and is owned by the
/// loader, so show the raw words with an ASCII column instead of inventing
/// fields. Names show up readable in the ASCII column, which is what makes
/// these tables inspectable at all.
fn bin(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("BIN data table");
    let words = bytes.len() / 4;
    out.note = Some(format!(
        "{} bytes / {words} words{}",
        bytes.len(),
        if bytes.len() % 4 == 0 {
            String::new()
        } else {
            format!(" ({} trailing bytes)", bytes.len() % 4)
        }
    ));
    let rows: Vec<Vec<String>> = (0..words.min(2000))
        .map(|index| {
            let at = index * 4;
            let word = rdr::u32_at(bytes, at).unwrap_or(0);
            let float = rdr::f32_at(bytes, at).unwrap_or(0.0);
            let ascii: String = bytes[at..at + 4]
                .iter()
                .map(|&byte| {
                    if (0x20..0x7f).contains(&byte) {
                        byte as char
                    } else {
                        '.'
                    }
                })
                .collect();
            vec![
                format!("{at:#06x}"),
                format!("{word:#010x}"),
                word.to_string(),
                if float.is_finite() && float.abs() > 1e-9 && float.abs() < 1e9 {
                    format!("{float:.4}")
                } else {
                    "-".into()
                },
                ascii,
            ]
        })
        .collect();
    let total = words as u64;
    out.sections.push(Section::new(
        "Words",
        &["at", "hex", "u32", "f32", "ascii"],
        rows,
        total,
    ));
    out
}

fn orb(bytes: &[u8]) -> Projection {
    use super::document::orb;
    let cameras = orb::cameras(bytes);
    let resources = orb::resources(bytes);
    let mut out = Projection::new("ORB round cameras");
    out.note = Some(format!(
        "{} cameras / {} resource paths",
        cameras.len(),
        resources.len()
    ));

    if !cameras.is_empty() {
        let rows: Vec<Vec<String>> = cameras
            .iter()
            .enumerate()
            .map(|(index, camera)| {
                vec![
                    index.to_string(),
                    camera.stage.clone(),
                    camera.label.clone(),
                    format!("{:.1}", camera.position[0]),
                    format!("{:.1}", camera.position[1]),
                    format!("{:.1}", camera.position[2]),
                ]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Cameras",
            &["#", "stage", "index", "X", "Y", "Z"],
            rows,
            total,
        ));
    }

    if !resources.is_empty() {
        let rows: Vec<Vec<String>> = resources
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let short = path
                    .rsplit_once("Data\\")
                    .map(|(_, rest)| rest.to_string())
                    .unwrap_or_else(|| path.clone());
                vec![index.to_string(), short, path.clone()]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Resources",
            &["#", "relative path", "raw path"],
            rows,
            total,
        ));
    }

    out
}

fn bst(bytes: &[u8]) -> Projection {
    use super::document::bst;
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

fn acf(bytes: &[u8]) -> Projection {
    use super::document::utf;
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

fn ufb(bytes: &[u8]) -> Projection {
    super::field::view(bytes, None, 1500)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UcbMode {
    Area,
    Class,
}

impl UcbMode {
    pub fn label(self) -> &'static str {
        match self {
            UcbMode::Area => "area",
            UcbMode::Class => "class",
        }
    }
}

fn ucb(bytes: &[u8]) -> Projection {
    ucb_at(bytes, UcbMode::Area)
}

pub fn ucb_at(bytes: &[u8], mode: UcbMode) -> Projection {
    const RECORD: usize = 0x20;
    const MAX_SIDE: usize = 1200;
    const MAX_AREAS: usize = 16;
    const MAX_CLASSES: usize = 12;

    let cells = bytes.len() / RECORD;
    let mut out = Projection::new("UCB · world map cells");

    if cells == 0 {
        out.note = Some("no complete 0x20-byte cell".to_string());
        return out;
    }

    let mut width = 0usize;
    let mut height = 0usize;
    let mut outside = 0u64;
    let mut classes: BTreeMap<u32, u64> = BTreeMap::new();
    for index in 0..cells {
        let at = index * RECORD;
        width = width.max(rdr::u32_at(bytes, at).unwrap_or(0) as usize);
        height = height.max(rdr::u32_at(bytes, at + 4).unwrap_or(0) as usize);
        let word = rdr::u32_at(bytes, at + 8).unwrap_or(0);
        if word == 0 {
            outside += 1;
        } else {
            *classes.entry(word >> 22).or_default() += 1;
        }
    }
    let grid_width = width + 1;
    let grid_height = height + 1;

    let step = grid_width.max(grid_height).div_ceil(MAX_SIDE).max(1);
    let out_width = grid_width.div_ceil(step);
    let out_height = grid_height.div_ceil(step);
    let mut rgba = vec![0u8; out_width * out_height * 4];
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[10, 12, 18, 255]);
    }

    struct Area {
        cells: u64,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
    }

    let mut areas: BTreeMap<u32, Area> = BTreeMap::new();
    for index in 0..cells {
        let at = index * RECORD;
        let x = rdr::u32_at(bytes, at).unwrap_or(0) as usize;
        let y = rdr::u32_at(bytes, at + 4).unwrap_or(0) as usize;
        let word = rdr::u32_at(bytes, at + 8).unwrap_or(0);
        if word == 0 {
            continue;
        }

        let area = word & 0xffff;
        let class = word >> 22;
        let px = (x / step).min(out_width - 1);
        let py = (y / step).min(out_height - 1);
        let (key, hue, saturation) = match mode {
            UcbMode::Area => (area, area_hue(area), 0.62),
            UcbMode::Class => (class, class_hue(class), 0.55),
        };
        let mut color = hsv(hue, saturation, 0.92);

        let left = x > 0
            && (rdr::u32_at(bytes, at - RECORD + 8).unwrap_or(0)
                >> if mode == UcbMode::Area { 0 } else { 22 })
                & 0xffff
                != key;
        let above = y > 0
            && (rdr::u32_at(bytes, at - grid_width * RECORD + 8).unwrap_or(0)
                >> if mode == UcbMode::Area { 0 } else { 22 })
                & 0xffff
                != key;
        let edge = left || above;
        if edge {
            color = hsv(hue, 0.30, 0.28);
        }
        put(&mut rgba, (py * out_width + px) * 4, color);

        let entry = areas.entry(area).or_insert(Area {
            cells: 0,
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        });
        entry.cells += 1;
        entry.x0 = entry.x0.min(x);
        entry.y0 = entry.y0.min(y);
        entry.x1 = entry.x1.max(x);
        entry.y1 = entry.y1.max(y);
    }

    out.note = Some(format!(
        "{cells} cells laid out as {grid_width}×{grid_height} (x right, y down) · {} areas · {} classes · {outside} cells with no region · shading by {} . Cell x runs along world x from -42480 at 32 units per cell, cell y along world z from -18416; the id is the mask index in Field.ufb, and re-painting those masks in +0x34 order reproduces this whole grid. The file stores no pixels: the map screen art ships as GUI/Worldmap.mbs + GUI/Worldmap.ftx, and each area's field background as FieldBG/AC*.mpd + AC*.ftx.",
        areas.len(),
        classes.len(),
        mode.label(),
    ));

    let grid = vec![
        vec!["cells".to_string(), cells.to_string()],
        vec!["width (x)".to_string(), grid_width.to_string()],
        vec!["height (y)".to_string(), grid_height.to_string()],
        vec!["cell size".to_string(), "0x20 bytes".to_string()],
        vec!["areas".to_string(), areas.len().to_string()],
        vec!["terrain classes".to_string(), classes.len().to_string()],
        vec!["all-zero cells".to_string(), outside.to_string()],
        vec![
            "shaded by".to_string(),
            match mode {
                UcbMode::Area => "area id (low 16 bits of +0x08)".to_string(),
                UcbMode::Class => "terrain class (bits 22..31 of +0x08)".to_string(),
            },
        ],
        vec![
            "draw step".to_string(),
            format!("1 px = {step}×{step} cells"),
        ],
    ];
    out.sections
        .push(Section::new("Grid", &["item", "value"], grid, 7));

    let layout = vec![
        vec![
            "+0x00".to_string(),
            "u32 x".to_string(),
            "column, 0..width-1".to_string(),
        ],
        vec![
            "+0x04".to_string(),
            "u32 y".to_string(),
            "row, 0..height-1".to_string(),
        ],
        vec![
            "+0x08".to_string(),
            "u32 packed".to_string(),
            "0 = outside the map; otherwise bits 0..15 = mask index in Field.ufb, bit 16..21 = 1 on every in-map cell, bits 22..31 = terrain class".to_string(),
        ],
        vec![
            "+0x0c".to_string(),
            "u32".to_string(),
            "0xff000000 in every cell of this file".to_string(),
        ],
        vec![
            "+0x10..0x20".to_string(),
            "16 bytes".to_string(),
            "zero in every cell of this file".to_string(),
        ],
    ];
    out.sections.push(Section::new(
        "Cell layout",
        &["offset", "field", "meaning"],
        layout,
        5,
    ));

    let mut ranked: Vec<(u32, &Area)> = areas.iter().map(|(id, area)| (*id, area)).collect();
    ranked.sort_by_key(|entry| std::cmp::Reverse(entry.1.cells));
    let rows: Vec<Vec<String>> = ranked
        .iter()
        .take(MAX_AREAS)
        .map(|(id, area)| {
            vec![
                id.to_string(),
                area.cells.to_string(),
                format!("({}, {})..({}, {})", area.x0, area.y0, area.x1, area.y1),
                format!("{}×{}", area.x1 - area.x0 + 1, area.y1 - area.y0 + 1),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Areas (by cell count)",
        &["area", "cells", "bbox", "size"],
        rows,
        areas.len() as u64,
    ));

    let mut classes_ranked: Vec<(u32, u64)> = classes.into_iter().collect();
    classes_ranked.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    let total: u64 = classes_ranked.iter().map(|(_, count)| count).sum();
    let class_rows: Vec<Vec<String>> = classes_ranked
        .iter()
        .take(MAX_CLASSES)
        .map(|(id, count)| {
            vec![
                id.to_string(),
                count.to_string(),
                format!("{:.1}%", 100.0 * *count as f64 / total.max(1) as f64),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Terrain classes",
        &["class", "cells", "share"],
        class_rows,
        classes_ranked.len() as u64,
    ));

    let legend = match mode {
        UcbMode::Area => format!(
            "Canvas {out_width}×{out_height} px = the {grid_width}×{grid_height} world grid (x right, y down, 1 px = {step}×{step} cells). Hue = the area each cell belongs to, i.e. the low 16 bits of `+0x08`; that number is the mask index inside Field.ufb, so one colour = one field area. Painting every Field.ufb mask cell at 32 world units per cell, in ascending +0x34 order, reproduces this grid cell for cell. Dark seams = where the area changes between neighbouring cells. The {outside} cells with no region are left near-black."
        ),
        UcbMode::Class => format!(
            "Canvas {out_width}×{out_height} px = the {grid_width}×{grid_height} world grid (x right, y down, 1 px = {step}×{step} cells). Hue = the terrain class, i.e. bits 22..31 of `+0x08`; {} classes appear in this file and what each one means is still unknown, so the colours only tell classes apart. Dark seams = where the class changes between neighbouring cells. The {outside} cells with no region are left near-black.",
            classes_ranked.len()
        ),
    };

    out.color = Some(ColorMap {
        width: out_width as u32,
        height: out_height as u32,
        rgba,
        legend,
    });

    out
}

fn scb(bytes: &[u8]) -> Projection {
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

fn inc(bytes: &[u8]) -> Projection {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<String> = text.lines().take(20_000).map(str::to_string).collect();
    let mut out = Projection::new("INC enum table");
    out.note = Some(format!("{} lines", text.lines().count()));
    out.text = Some(lines);
    out
}

#[derive(Clone, Copy)]
struct Extent {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Extent {
    fn empty() -> Self {
        Self {
            x0: f32::MAX,
            y0: f32::MAX,
            x1: f32::MIN,
            y1: f32::MIN,
        }
    }

    fn add(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }

    fn is_empty(self) -> bool {
        self.x0 > self.x1 || self.y0 > self.y1
    }

    fn width(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    fn height(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }
}

fn stroke(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    a: (i32, i32),
    b: (i32, i32),
    color: [u8; 3],
) {
    let steps = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max(1);
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = (a.0 as f32 + (b.0 - a.0) as f32 * t).round() as i32;
        let y = (a.1 as f32 + (b.1 - a.1) as f32 * t).round() as i32;
        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
            put(rgba, (y as usize * width + x as usize) * 4, color);
        }
    }
}

/// One panel is a quad in page space (`corners`), its atlas rect (`uv`) and the
/// page it samples. Plotting every quad top-down shows how a background is
/// assembled: where the pieces overlap, and which page each one comes from.
/// Some MPDs reuse one world rectangle for every panel and only vary the atlas
/// rect (`AC00_00F2` is 64 quads of 256×256 over 2 pages, both pages tiling the
/// whole atlas the same way). A layout plot then collapses to a single square,
/// so plot the atlas - one horizontal band per page, so pages that share their
/// tiling stay comparable instead of hiding each other.
fn mpd_atlas(panels: &[super::field::Panel]) -> Option<ColorMap> {
    const WIDTH: usize = 512;
    const HEIGHT: usize = 512;
    if panels.is_empty() {
        return None;
    }
    let pages: std::collections::BTreeSet<u16> = panels.iter().map(|panel| panel.page).collect();
    let bands = pages.len().max(1);
    let band_height = HEIGHT / bands;
    if band_height < 8 {
        return None;
    }
    let slot = |page: u16| -> Option<usize> { pages.iter().position(|value| *value == page) };

    let mut depth = vec![0u16; WIDTH * HEIGHT];
    for panel in panels {
        let Some(band) = slot(panel.page) else {
            continue;
        };
        let top = band * band_height;
        let (mut u0, mut v0, mut u1, mut v1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for uv in &panel.uv {
            if !uv.0.is_finite() || !uv.1.is_finite() {
                continue;
            }
            u0 = u0.min(uv.0);
            v0 = v0.min(uv.1);
            u1 = u1.max(uv.0);
            v1 = v1.max(uv.1);
        }
        if u0 > u1 || v0 > v1 {
            continue;
        }
        let x0 = ((u0.clamp(0.0, 1.0) * WIDTH as f32) as usize).min(WIDTH - 1);
        let x1 = ((u1.clamp(0.0, 1.0) * WIDTH as f32) as usize).min(WIDTH - 1);
        let y0 = top + ((v0.clamp(0.0, 1.0) * band_height as f32) as usize).min(band_height - 1);
        let y1 = top + ((v1.clamp(0.0, 1.0) * band_height as f32) as usize).min(band_height - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                depth[y * WIDTH + x] = depth[y * WIDTH + x].saturating_add(1);
            }
        }
    }

    let mut rgba = vec![0u8; WIDTH * HEIGHT * 4];
    for index in 0..WIDTH * HEIGHT {
        let band = index / WIDTH / band_height.max(1);
        let color = if depth[index] == 0 {
            [12, 14, 20]
        } else {
            let ramp = 0.34 + 0.28 * (depth[index].min(4) as f32) / 4.0;
            let page = pages.iter().nth(band).copied().unwrap_or(0);
            hsv(area_hue(page as u32), 0.55, ramp)
        };
        put(&mut rgba, index * 4, color);
    }
    for panel in panels {
        let Some(band) = slot(panel.page) else {
            continue;
        };
        let top = band * band_height;
        let color = hsv(area_hue(panel.page as u32), 0.30, 0.98);
        let points: Vec<(i32, i32)> = panel
            .uv
            .iter()
            .map(|uv| {
                (
                    ((uv.0.clamp(0.0, 1.0) * WIDTH as f32) as i32).min(WIDTH as i32 - 1),
                    (top as i32
                        + ((uv.1.clamp(0.0, 1.0) * band_height as f32) as i32)
                            .min(band_height as i32 - 1)),
                )
            })
            .collect();
        for edge in 0..4 {
            stroke(
                &mut rgba,
                WIDTH,
                HEIGHT,
                points[edge],
                points[(edge + 1) % 4],
                color,
            );
        }
    }

    Some(ColorMap {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        rgba,
        legend: format!(
            "Atlas usage instead of a layout: every panel shares the same world rectangle, so the map would collapse. One band per texture page, in page order from the top ({} band{}); inside a band u runs 0..1 to the right and v runs 0..1 downwards. Hue = page, brightness = panels covering that texel, bright outline = one panel's uv rect. {} panels.",
            bands,
            if bands == 1 { "" } else { "s" },
            panels.len(),
        ),
    })
}

fn mpd_layout(panels: &[super::field::Panel], extent: Extent) -> Option<ColorMap> {
    const MAX_SIDE: f32 = 640.0;
    if panels.is_empty() || extent.is_empty() {
        return None;
    }
    let span_x = extent.width().max(1.0);
    let span_y = extent.height().max(1.0);
    let scale = (MAX_SIDE / span_x).min(MAX_SIDE / span_y).max(0.001);
    let width = (((span_x * scale).round() as usize) + 1).clamp(2, 640);
    let height = (((span_y * scale).round() as usize) + 1).clamp(2, 640);
    let pixel = |x: f32, y: f32| -> (i32, i32) {
        (
            (((x - extent.x0) * scale) as i32).clamp(0, width as i32 - 1),
            (((y - extent.y0) * scale) as i32).clamp(0, height as i32 - 1),
        )
    };

    let mut depth = vec![0u16; width * height];
    let mut page = vec![0u16; width * height];
    for panel in panels {
        let top = panel.corners.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        let bottom = panel.corners.iter().map(|c| c.1).fold(f32::MIN, f32::max);
        let (_, top_px) = pixel(0.0, top);
        let (_, bottom_px) = pixel(0.0, bottom);
        for py in top_px..=bottom_px {
            let world_y = extent.y0 + (py as f32 + 0.5) / scale;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for edge in 0..4 {
                let a = panel.corners[edge];
                let b = panel.corners[(edge + 1) % 4];
                let spans =
                    (a.1 <= world_y && b.1 >= world_y) || (b.1 <= world_y && a.1 >= world_y);
                if !spans || (a.1 - b.1).abs() < 1e-6 {
                    continue;
                }
                let t = (world_y - a.1) / (b.1 - a.1);
                let x = a.0 + (b.0 - a.0) * t;
                left = left.min(x);
                right = right.max(x);
            }
            if left > right {
                continue;
            }
            let (first, _) = pixel(left, world_y);
            let (last, _) = pixel(right, world_y);
            for px in first..=last {
                let at = py as usize * width + px as usize;
                depth[at] = depth[at].saturating_add(1);
                page[at] = panel.page;
            }
        }
    }

    let mut rgba = vec![0u8; width * height * 4];
    for index in 0..width * height {
        let color = if depth[index] == 0 {
            [12, 14, 20]
        } else {
            let ramp = 0.30 + 0.28 * (depth[index].min(4) as f32) / 4.0;
            hsv(area_hue(page[index] as u32), 0.55, ramp)
        };
        put(&mut rgba, index * 4, color);
    }
    for panel in panels {
        let color = hsv(area_hue(panel.page as u32), 0.30, 0.98);
        let points: Vec<(i32, i32)> = panel
            .corners
            .iter()
            .map(|corner| pixel(corner.0, corner.1))
            .collect();
        for edge in 0..4 {
            stroke(
                &mut rgba,
                width,
                height,
                points[edge],
                points[(edge + 1) % 4],
                color,
            );
        }
    }

    Some(ColorMap {
        width: width as u32,
        height: height as u32,
        rgba,
        legend: format!(
            "Top view in page space: x runs {:.0}..{:.0} to the right, y runs {:.0}..{:.0} downwards, 1 px = {:.2} units. Hue = the texture page a panel samples (`texIndex` at +0x04), brightness = how many panels overlap that pixel, bright outline = one panel's four corners. {} panels from {} pages.",
            extent.x0,
            extent.x1,
            extent.y0,
            extent.y1,
            1.0 / scale,
            panels.len(),
            panels.iter().map(|panel| panel.page).collect::<std::collections::BTreeSet<_>>().len(),
        ),
    })
}

fn mpd(bytes: &[u8]) -> Projection {
    use super::field;

    let panels = field::panels(bytes);
    let version = rdr::u32_at(bytes, 0x10).unwrap_or(0);
    let count = rdr::u32_at(bytes, 0x14).unwrap_or(0) as usize;
    let payload = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let origin = rdr::u32_at(bytes, 8).unwrap_or(0) as usize;

    let mut out = Projection::new("MPD panel layout");
    if panels.is_empty() {
        out.note = Some(format!("no 0xA0 panel record; file {} B", bytes.len()));
        return out;
    }

    let mut pages: BTreeMap<u16, (usize, Extent, Extent)> = BTreeMap::new();
    let mut extent = Extent::empty();
    let mut area = 0.0f64;
    let mut outside_uv = 0usize;

    for panel in &panels {
        let mut box_ = Extent::empty();
        let mut uv_box = Extent::empty();
        for corner in &panel.corners {
            box_.add(corner.0, corner.1);
            extent.add(corner.0, corner.1);
        }
        let mut outside = false;
        for uv in &panel.uv {
            uv_box.add(uv.0, uv.1);
            if !(0.0..=1.0).contains(&uv.0) || !(0.0..=1.0).contains(&uv.1) {
                outside = true;
            }
        }
        if outside {
            outside_uv += 1;
        }
        area += (box_.width() as f64) * (box_.height() as f64);
        let entry = pages
            .entry(panel.page)
            .or_insert((0, Extent::empty(), Extent::empty()));
        entry.0 += 1;
        for corner in &panel.corners {
            entry.1.add(corner.0, corner.1);
        }
        for uv in &panel.uv {
            entry.2.add(uv.0, uv.1);
        }
    }

    let span = (extent.width().max(1.0) * extent.height().max(1.0)) as f64;
    let closure = origin + count * 0xa0 == bytes.len() && payload == count * 0xa0;
    out.note = Some(format!(
        "{} panels over {} pages · extent {:.0}×{:.0} units · quad area {:.2}× the extent{}",
        panels.len(),
        pages.len(),
        extent.width(),
        extent.height(),
        area / span,
        if closure {
            ""
        } else {
            " · layout does not close"
        }
    ));

    let header = vec![
        vec!["version (+0x10)".to_string(), version.to_string()],
        vec!["count (+0x14)".to_string(), count.to_string()],
        vec!["payload (+0x04)".to_string(), format!("{payload} B")],
        vec!["dataOffset (+0x08)".to_string(), format!("{origin:#x}")],
        vec!["record size".to_string(), "0xA0 bytes".to_string()],
        vec!["file size".to_string(), format!("{} B", bytes.len())],
        vec![
            "closure".to_string(),
            if closure {
                format!("{origin:#x} + {count} × 0xA0 == file length")
            } else {
                format!("{origin:#x} + {} × 0xA0 != {}", count, bytes.len())
            },
        ],
        vec![
            "uv outside 0..1".to_string(),
            format!("{outside_uv} panels"),
        ],
    ];
    out.sections
        .push(Section::new("Header", &["item", "value"], header, 7));

    let total = panels.len().max(1) as f64;
    let page_rows: Vec<Vec<String>> = pages
        .iter()
        .map(|(page, (count, world, uv))| {
            vec![
                page.to_string(),
                count.to_string(),
                format!("{:.1}%", 100.0 * *count as f64 / total),
                format!(
                    "({:.0}, {:.0})..({:.0}, {:.0})",
                    world.x0, world.y0, world.x1, world.y1
                ),
                format!("{:.0}×{:.0}", world.width(), world.height()),
                format!("({:.3}, {:.3})..({:.3}, {:.3})", uv.x0, uv.y0, uv.x1, uv.y1),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Pages",
        &["page", "panels", "share", "world bbox", "size", "uv bbox"],
        page_rows,
        pages.len() as u64,
    ));

    let mut rows = Vec::new();
    for (index, panel) in panels.iter().take(300).enumerate() {
        let at = origin + index * 0xa0;
        let record = bytes.get(at..at + 0xa0).unwrap_or(&[]);
        let flags = rdr::u32_at(record, 0).unwrap_or(0);
        let name = record
            .get(0x68..0xa0)
            .map(rdr::c_string)
            .unwrap_or_default();
        let mut box_ = Extent::empty();
        let mut uv_box = Extent::empty();
        for corner in &panel.corners {
            box_.add(corner.0, corner.1);
        }
        for uv in &panel.uv {
            uv_box.add(uv.0, uv.1);
        }
        rows.push(vec![
            index.to_string(),
            panel.page.to_string(),
            format!("0x{flags:x}"),
            name,
            format!("({:.0}, {:.0})", box_.x0, box_.y0),
            format!("{:.0}×{:.0}", box_.width(), box_.height()),
            format!(
                "({:.3}, {:.3})..({:.3}, {:.3})",
                uv_box.x0, uv_box.y0, uv_box.x1, uv_box.y1
            ),
        ]);
    }
    out.sections.push(Section::new(
        "Panels",
        &["#", "page", "flags", "name", "origin", "size", "uv rect"],
        rows,
        panels.len() as u64,
    ));

    let distinct = panels
        .iter()
        .map(|panel| {
            let mut box_ = Extent::empty();
            for corner in &panel.corners {
                box_.add(corner.0, corner.1);
            }
            (
                box_.x0.round() as i32,
                box_.y0.round() as i32,
                box_.x1.round() as i32,
                box_.y1.round() as i32,
            )
        })
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if distinct * 4 < panels.len() {
        out.title = "MPD panel atlas".to_string();
        out.color = mpd_atlas(&panels);
    } else {
        out.color = mpd_layout(&panels, extent);
    }
    out
}

fn ctb(bytes: &[u8]) -> Projection {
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
