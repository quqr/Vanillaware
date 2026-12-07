use std::path::Path;

use crate::content::{ColorMap, Projection, Section};

use super::catalog::{default_scope, default_window, maps};
use super::projection::{header, scene_legend};
use super::render::{compose_window_with, read_pair, Render};
use super::types::{Layout, Pair, MASK_CELL, MASK_UNDERLAY, WORLD_X0, WORLD_Z0};
use super::verify::{area_image, cross_check};

const MAX_AREAS: usize = 24;

pub fn view_layout(
    layout: &Layout,
    bytes: &[u8],
    dir: Option<&Path>,
    map: Option<&str>,
    x0: Option<f32>,
    width: f32,
    max_side: u32,
    render: Render,
) -> Projection {
    let (mut out, mut header_rows) = header(layout);

    let catalog = maps(layout);
    let total_names = layout.samples.len() + layout.group_names.len() + layout.names.len();
    let width = width.clamp(400.0, 12000.0);
    let scope = map
        .map(|name| name.to_string())
        .or_else(|| default_scope(layout, width).map(|(_, stage, _)| stage));

    let rendered = scope.and_then(|scope| {
        let dir = dir?;
        let x0 = x0.unwrap_or_else(|| default_window(layout, &scope, width));
        let load = |pair: &Pair| read_pair(dir, pair);
        compose_window_with(bytes, layout, &scope, x0, width, &load, max_side, render)
    });

    if let Some(scene) = rendered {
        let legend = scene_legend(&scene);
        out.color = Some(ColorMap {
            width: scene.raster.width,
            height: scene.raster.height,
            rgba: scene.raster.rgba.clone(),
            legend,
        });
        header_rows.push(vec!["layer set".to_string(), scene.map.clone()]);
        header_rows.push(vec![
            "world window".to_string(),
            format!(
                "x {}..{} · {} layers · {} panels · {} props ({}) · {} ground tiles",
                scene.window[0].round(),
                scene.window[2].round(),
                scene.layers,
                scene.drawn,
                scene.models,
                scene.quads,
                scene.tiles
            ),
        ]);
    } else if let Some((width, height, rgba, legend)) = area_image(layout, bytes) {
        out.color = Some(ColorMap {
            width,
            height,
            rgba,
            legend,
        });
    }
    if let Some(dir) = dir {
        if let Ok(ucb) = std::fs::read(dir.join("Field.ucb")) {
            if let Some(m) = cross_check(layout, bytes, &ucb) {
                header_rows.push(vec![
                    "ucb match".to_string(),
                    format!("{:.3}% of {} cells", m.share() * 100.0, m.cells),
                ]);
                let rows = vec![
                    row2("cells compared", m.cells as u32),
                    vec!["identical".to_string(), m.same.to_string()],
                    vec!["mask cells painted".to_string(), m.painted.to_string()],
                    vec!["mask cells clipped".to_string(), m.clipped.to_string()],
                    vec!["cells with no region".to_string(), m.open.to_string()],
                    vec!["underlay masks painted first".to_string(), m.underlay.to_string()],
                    vec![
                        "first mismatch".to_string(),
                        match m.first {
                            Some((x, y, actual, painted)) => format!(
                                "({x}, {y}) ucb {actual} vs painted {painted}"
                            ),
                            None => "none".to_string(),
                        },
                    ],
                    vec![
                        "rule".to_string(),
                        format!(
                            "paint every mask cell (0x6641) at grid({}, {}) + cell x {MASK_CELL} in order of its +0x34 field; masks flagged {MASK_UNDERLAY:#06x} go first and end up fully covered",
                            WORLD_X0, WORLD_Z0
                        ),
                    ],
                ];
                let total = m.cells;
                out.sections.push(Section::new(
                    "UCB cross-check",
                    &["item", "value"],
                    rows,
                    total,
                ));
            }
        }
    }
    out.sections.push(Section::new(
        "Header (cross-checked counts)",
        &["item", "value"],
        header_rows,
        15,
    ));

    let map_rows: Vec<Vec<String>> = catalog
        .iter()
        .take(28)
        .map(|entry| {
            vec![
                entry.name.clone(),
                entry.group.clone(),
                entry.files.len().to_string(),
                entry.layers.to_string(),
                entry.tiles.to_string(),
                format!(
                    "{:.0}×{:.0}",
                    entry.window[2] - entry.window[0],
                    entry.window[3] - entry.window[1]
                ),
                format!(
                    "({:.0}, {:.0})..({:.0}, {:.0})",
                    entry.window[0], entry.window[1], entry.window[2], entry.window[3]
                ),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Layer sets (one battlefield stage each)",
        &[
            "stage",
            "battlefield",
            "files",
            "layers",
            "tiles",
            "size",
            "world box",
        ],
        map_rows,
        catalog.len() as u64,
    ));

    let layer_rows = vec![
        row3("+0x00", "3 × f32", "layer box min (x, y, z)"),
        row3("+0x0c", "3 × f32", "layer box max"),
        row3("+0x18", "u32", "tint RGBA"),
        row3("+0x1c", "u32", "fog RGB, 0xffffff = none"),
        row3("+0x20", "f32", "box center x"),
        row3(
            "+0x24",
            "f32",
            "quad centre y (same triple as +0x20 / +0x28)",
        ),
        row3("+0x28", "f32", "box center z"),
        row3("+0x2c", "u32", "rotation words, zero in 92% of layers"),
        row3("+0x30", "2 × u16", "scale x / y, 1.0 = 0x1000"),
        row3(
            "+0x34",
            "u16",
            "flags: bit 2 = page panel (clear = prop of the paired .mbs); the other bits are not decoded yet",
        ),
        row3("+0x36", "u8", "extension block index"),
        row3(
            "+0x37",
            "u8",
            "draw band 0/1, folded into the runtime sort key",
        ),
        row3("+0x38", "u8", "slot number from 16, 0xff on model layers"),
        row3("+0x39", "s8", "resource pair index"),
        row3(
            "+0x3a",
            "u16",
            "quad index, & 0x7ff: a page panel when bit 2 of +0x34 is set, otherwise a prop (skeleton) of the paired .mbs",
        ),
        row3(
            "+0x3c",
            "u16",
            "angle in degrees, non-zero on 11 layers only",
        ),
        row3("+0x3e", "u16", "sample index, & 0x7ff, 2047 = none"),
    ];
    out.sections.push(Section::new(
        "Layer record (0x40 bytes)",
        &["offset", "type", "meaning"],
        layer_rows,
        17,
    ));

    let vertex_rows = vec![
        row3("+0x00", "f32 x", "local x"),
        row3("+0x04", "f32 y", "local y"),
        row3("+0x08", "f32", "zero in all 1587606 extension vertices"),
        row3("+0x0c", "u32", "vertex RGBA"),
        row3("+0x10", "f32 u", "atlas u"),
        row3("+0x14", "f32 v", "atlas v"),
    ];
    out.sections.push(Section::new(
        "Vertex (0x18 bytes, shared by extension blocks and group entries)",
        &["offset", "type", "meaning"],
        vertex_rows,
        6,
    ));

    let area_rows: Vec<Vec<String>> = layout
        .masks
        .iter()
        .take(MAX_AREAS)
        .enumerate()
        .map(|(index, mask)| {
            vec![
                index.to_string(),
                format!(
                    "({:.0}, {:.0})..({:.0}, {:.0})",
                    mask.world[0], mask.world[2], mask.world[3], mask.world[5]
                ),
                format!(
                    "({}, {})..({}, {})",
                    mask.rect[0], mask.rect[1], mask.rect[2], mask.rect[3]
                ),
                format!(
                    "{:.1}%",
                    100.0 * mask.marked as f64 / mask.cells.max(1) as f64
                ),
                mask.sample.to_string(),
                match layout.area_name(mask) {
                    Some(name) => format!("{} · {name}", mask.group),
                    None => "—".to_string(),
                },
                format!("{:#06x}", mask.flag),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Area masks (first 24)",
        &[
            "#",
            "world box",
            "cell rect",
            "marked",
            "sample",
            "area",
            "kind",
        ],
        area_rows,
        layout.masks.len() as u64,
    ));

    let f_rows: Vec<Vec<String>> = layout
        .f_records
        .iter()
        .map(|record| {
            vec![
                format!("{:#x}", record.at),
                format!(
                    "x {:.0}..{:.0}, z {:.0}..{:.0}",
                    record.rect[0], record.rect[2], record.rect[1], record.rect[3],
                ),
                record
                    .tags
                    .iter()
                    .map(|tag| tag.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "F records (world rectangles)",
        &["offset", "rect", "tags"],
        f_rows,
        layout.f_records.len() as u64,
    ));

    let pair_rows: Vec<Vec<String>> = layout
        .pairs
        .iter()
        .take(48)
        .map(|pair| vec![pair.model.clone(), pair.texture.clone()])
        .collect();
    out.sections.push(Section::new(
        "Resource pairs",
        &["model / panels", "texture atlas"],
        pair_rows,
        layout.pairs.len() as u64,
    ));

    let mut name_rows: Vec<Vec<String>> = Vec::new();
    for (index, name) in layout.samples.iter().take(6).enumerate() {
        name_rows.push(vec!["sample".to_string(), index.to_string(), name.clone()]);
    }
    for (index, name) in layout.group_names.iter().take(6).enumerate() {
        name_rows.push(vec!["group".to_string(), index.to_string(), name.clone()]);
    }
    for (index, name) in layout.names.iter().enumerate() {
        name_rows.push(vec!["name".to_string(), index.to_string(), name.clone()]);
    }
    out.sections.push(Section::new(
        "Name pool (first of each block)",
        &["block", "#", "text"],
        name_rows,
        total_names as u64,
    ));

    out
}

pub(crate) fn row2(key: &str, value: u32) -> Vec<String> {
    vec![key.to_string(), value.to_string()]
}

pub(crate) fn row3(offset: &str, kind: &str, meaning: &str) -> Vec<String> {
    vec![offset.to_string(), kind.to_string(), meaning.to_string()]
}
