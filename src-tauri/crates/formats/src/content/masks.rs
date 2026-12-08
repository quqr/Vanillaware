use std::collections::BTreeMap;

use super::base::{area_hue, class_hue, hsv, put, ColorMap, Projection, Section, Series};
use crate::document::rdr;

pub(crate) fn drg(bytes: &[u8]) -> Projection {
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

/// VoiceSpeak.vs2 is the voice-line lookup table: `u32 count`, then `count`
/// ascending u32 voice ids, then `count` u64 masks. The view shows the parts
/// that are actually measurable - how the id space is allocated in contiguous
/// blocks, how densely each of the 64 mask bits fires, and the entries
/// themselves. What the mask bits *mean* is not decoded; the corpus only
/// proves they are used as 1..6 contiguous runs anchored at bit 1.
pub(crate) fn vs2(bytes: &[u8]) -> Projection {
    let count = rdr::u32_at(bytes, 0).unwrap_or(0) as usize;
    let mut out = Projection::new("VoiceSpeak voice lookup");
    let ids_at = 0x10;
    let mask_at = ids_at + count * 4;
    let expected = mask_at + count * 8;
    if expected != bytes.len() {
        out.note = Some(format!(
            "{count} entries but 16 + {count}×4 + {count}×8 = {expected} (file {})",
            bytes.len()
        ));
        return out;
    }

    let ids: Vec<u32> = (0..count)
        .map(|index| rdr::u32_at(bytes, ids_at + index * 4).unwrap_or(0))
        .collect();

    // Contiguous id runs: the id space is allocated in blocks, and the block
    // starts are the file's real structure.
    let mut runs: Vec<(u32, u32, usize)> = Vec::new();
    let mut run_start = 0usize;
    for index in 1..=count {
        let broken = index == count || ids[index] != ids[index - 1] + 1;
        if broken {
            runs.push((ids[run_start], ids[index - 1], index - run_start));
            run_start = index;
        }
    }

    out.note = Some(format!(
        "{count} voice ids (ascending) -> one u64 mask each, {} contiguous id blocks from {} to {}. \
         The mask is 1..6 contiguous runs of set bits, almost always anchored at bit 1; \
         what each bit selects is not decoded.",
        runs.len(),
        ids.first().copied().unwrap_or(0),
        ids.last().copied().unwrap_or(0),
    ));

    let mut ordered = runs.clone();
    ordered.sort_by_key(|(start, end, _)| std::cmp::Reverse(end - start));
    let rows: Vec<Vec<String>> = ordered
        .iter()
        .take(60)
        .map(|(start, end, size)| {
            vec![
                format!("{start}..{end}"),
                size.to_string(),
                format!("{:.1}%", 100.0 * *size as f64 / count.max(1) as f64),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Id blocks (largest first)",
        &["voice id range", "entries", "share"],
        rows,
        runs.len() as u64,
    ));

    // Per-bit coverage: how many entries set each bit. A line profile is far
    // more legible than the per-entry matrix it replaces.
    let mut coverage = vec![0u64; 64];
    let mut zero_masks = 0u64;
    for index in 0..count {
        let mask = rdr::u64_at(bytes, mask_at + index * 8).unwrap_or(0);
        if mask == 0 {
            zero_masks += 1;
            continue;
        }
        for bit in 0..64 {
            if mask >> bit & 1 == 1 {
                coverage[bit] += 1;
            }
        }
    }
    let share: Vec<f32> = coverage
        .iter()
        .map(|hits| (100.0 * *hits as f64 / count.max(1) as f64) as f32)
        .collect();
    out.series = Some(Series {
        label: "% of entries with the bit set".to_string(),
        points: share,
        note: Some("x = mask bit 0..63, y = share of entries. Bit 0 is rare (a special case); usage decays toward bit 63 because runs extend from bit 1 by varying length".to_string()),
    });

    let mut rows = Vec::new();
    for index in 0..count.min(200) {
        let mask = rdr::u64_at(bytes, mask_at + index * 8).unwrap_or(0);
        rows.push(vec![
            index.to_string(),
            ids[index].to_string(),
            format!("{mask:016x}"),
            mask.count_ones().to_string(),
        ]);
    }
    out.sections.push(Section::new(
        "Entries",
        &["#", "voice id", "mask", "bits set"],
        rows,
        count as u64,
    ));

    let facts = vec![
        vec![
            "layout".to_string(),
            "16 + count*4 (ids) + count*8 (masks), no magic".to_string(),
        ],
        vec!["entries".to_string(), count.to_string()],
        vec![
            "id range".to_string(),
            format!(
                "{} .. {} in {} blocks",
                ids.first().copied().unwrap_or(0),
                ids.last().copied().unwrap_or(0),
                runs.len()
            ),
        ],
        vec![
            "zero masks".to_string(),
            format!("{zero_masks} entries set no bit"),
        ],
        vec![
            "mask shape".to_string(),
            "1..6 contiguous runs, anchored at bit 1 (semantics not decoded)".to_string(),
        ],
    ];
    out.sections
        .push(Section::new("Facts", &["item", "value"], facts, 5));

    out
}

pub(crate) fn ufb(bytes: &[u8]) -> Projection {
    crate::field::view(bytes, None, 1500)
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

pub(crate) fn ucb(bytes: &[u8]) -> Projection {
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
