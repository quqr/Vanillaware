use crate::content::{area_hue, hsv};
use crate::document::rdr;
use crate::raster::Raster;

use super::types::{
    Layout, COLUMNS, GRID_COLUMNS, GRID_ROWS, MASK_CELL, MASK_UNDERLAY, ROWS, WORLD_X0, WORLD_Z0,
};

pub struct Check {
    pub id: &'static str,
    pub what: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub fn checks(layout: &Layout, size: usize) -> Vec<Check> {
    let counts = layout.counts;
    let derived = layout.derived;
    let mut out = Vec::new();

    out.push(Check {
        id: "ufb.eof",
        what: "every byte is consumed by a section (slack = 0)",
        ok: layout.end == size,
        detail: format!("ends at 0x{:x} / file 0x{size:x}", layout.end),
    });
    out.push(Check {
        id: "ufb.tiles",
        what: "records fill the 138 x 105 tile grid and carry column = index % 138, row = index / 138",
        ok: layout.records.len() == counts.records as usize
            && counts.records as usize == COLUMNS * ROWS
            && layout
                .records
                .iter()
                .enumerate()
                .all(|(index, record)| {
                    record.column as usize == index % COLUMNS
                        && record.row as usize == index / COLUMNS
                }),
        detail: format!(
            "{}/{} records, {} x {} tiles",
            layout.records.len(),
            counts.records,
            COLUMNS,
            ROWS
        ),
    });
    out.push(Check {
        id: "ufb.objects",
        what: "model objects + panel objects equals the object count, and both match the layers",
        ok: counts.model_objects + counts.panel_objects == counts.objects
            && derived.model_layers + counts.f_records as u64 == counts.model_objects as u64
            && derived.panel_layers == counts.panel_objects as u64,
        detail: format!(
            "{} + {} = {} ; {} model layers + {} F records, {} panel layers",
            counts.model_objects,
            counts.panel_objects,
            counts.objects,
            derived.model_layers,
            counts.f_records,
            derived.panel_layers
        ),
    });
    out.push(Check {
        id: "ufb.f_records",
        what: "every F record is a non-degenerate world rectangle followed by four u16 tags",
        ok: layout.f_records.len() == counts.f_records as usize
            && layout
                .f_records
                .iter()
                .all(|record| record.rect[0] < record.rect[2] && record.rect[1] < record.rect[3]),
        detail: format!(
            "{} rectangles, tags {}",
            layout.f_records.len(),
            layout
                .f_records
                .first()
                .map(|record| record
                    .tags
                    .iter()
                    .map(|tag| tag.to_string())
                    .collect::<Vec<_>>()
                    .join(", "))
                .unwrap_or_default()
        ),
    });
    out.push(Check {
        id: "ufb.groups",
        what: "group block count equals the sum of the per-record group counts",
        ok: derived.group_blocks == counts.group_blocks as u64,
        detail: format!(
            "{} blocks, {} entries",
            derived.group_blocks, derived.group_entries
        ),
    });
    out.push(Check {
        id: "ufb.masks",
        what: "mask count matches the header and every mask carries its own index",
        ok: layout.masks.len() == counts.masks as usize
            && layout
                .masks
                .iter()
                .enumerate()
                .all(|(index, mask)| mask.id as usize == index),
        detail: format!("{} masks", layout.masks.len()),
    });
    out.push(Check {
        id: "ufb.mask.cell",
        what: "every mask rectangle spans its world box at 32 world units per cell",
        ok: layout.masks.iter().all(|mask| {
            let width = (mask.rect[2] - mask.rect[0] + 1) as f32 * MASK_CELL;
            let height = (mask.rect[3] - mask.rect[1] + 1) as f32 * MASK_CELL;
            (width - (mask.world[3] - mask.world[0])).abs() < 1.0
                && (height - (mask.world[5] - mask.world[2])).abs() < 1.0
        }),
        detail: format!("{} masks at {MASK_CELL} units per cell", layout.masks.len()),
    });
    out.push(Check {
        id: "ufb.world",
        what: "every mask box sits inside the 2199 x 1311 world grid of Field.ucb",
        ok: layout.masks.iter().all(|mask| {
            mask.world[0] >= WORLD_X0 - 1.0
                && mask.world[3] <= WORLD_X0 + GRID_COLUMNS as f32 * MASK_CELL + 1.0
                && mask.world[2] >= WORLD_Z0 - 1.0
                && mask.world[5] <= WORLD_Z0 + GRID_ROWS as f32 * MASK_CELL + 1.0
        }),
        detail: format!(
            "world x {}..{}, z {}..{} at {MASK_CELL} units per cell",
            WORLD_X0,
            WORLD_X0 + GRID_COLUMNS as f32 * MASK_CELL,
            WORLD_Z0,
            WORLD_Z0 + GRID_ROWS as f32 * MASK_CELL
        ),
    });
    out.push(Check {
        id: "ufb.pairs",
        what: "resource pair count matches the header",
        ok: layout.pairs.len() == counts.pairs as usize,
        detail: format!("{}/{}", layout.pairs.len(), counts.pairs),
    });
    out.push(Check {
        id: "ufb.names",
        what: "the name pool holds samples + group names + names and ends at EOF",
        ok: layout.samples.len() == counts.samples as usize
            && layout.group_names.len() == counts.groups as usize
            && layout.names.len() == counts.names as usize
            && layout.end == size,
        detail: format!(
            "{} samples + {} groups + {} names = {}",
            layout.samples.len(),
            layout.group_names.len(),
            layout.names.len(),
            layout.samples.len() + layout.group_names.len() + layout.names.len()
        ),
    });

    out
}

pub struct Grid {
    pub ids: Vec<u16>,
    pub painted: u64,
    pub underlay: u32,
    pub outside: u64,
}

impl Grid {
    pub fn at(&self, column: usize, row: usize) -> u16 {
        self.ids[row * GRID_COLUMNS + column]
    }
}

pub fn grid_x(world_x: f32) -> f32 {
    (world_x - WORLD_X0) / MASK_CELL
}

pub fn grid_y(world_z: f32) -> f32 {
    (world_z - WORLD_Z0) / MASK_CELL
}

pub fn rasterise(layout: &Layout, bytes: &[u8]) -> Grid {
    let mut ids = vec![0u16; GRID_COLUMNS * GRID_ROWS];
    let mut order: Vec<usize> = (0..layout.masks.len()).collect();
    order.sort_by_key(|index| {
        let mask = &layout.masks[*index];
        (
            u8::from(mask.flag != MASK_UNDERLAY),
            mask.sample,
            std::cmp::Reverse(*index),
        )
    });

    let mut painted = 0u64;
    let mut underlay = 0u32;
    let mut outside = 0u64;
    for index in order {
        let mask = &layout.masks[index];
        if mask.flag == MASK_UNDERLAY {
            underlay += 1;
        }
        let width = (mask.rect[2] - mask.rect[0] + 1).max(1) as usize;
        let height = (mask.rect[3] - mask.rect[1] + 1).max(1) as usize;
        for row in 0..height {
            let y = grid_y(mask.world[2] + row as f32 * MASK_CELL).round();
            let inside_row = (0.0..GRID_ROWS as f32).contains(&y);
            let py = if inside_row { y as usize } else { 0 };
            for column in 0..width {
                let word = rdr::u32_at(bytes, mask.data + (row * width + column) * 4).unwrap_or(0);
                if word >> 16 != 0x6641 {
                    continue;
                }
                let x = grid_x(mask.world[0] + column as f32 * MASK_CELL).round();
                if !inside_row || !(0.0..GRID_COLUMNS as f32).contains(&x) {
                    outside += 1;
                    continue;
                }
                ids[py * GRID_COLUMNS + x as usize] = index as u16;
                painted += 1;
            }
        }
    }

    Grid {
        ids,
        painted,
        underlay,
        outside,
    }
}

pub struct Match {
    pub cells: u64,
    pub same: u64,
    pub open: u64,
    pub painted: u64,
    pub clipped: u64,
    pub underlay: u32,
    pub first: Option<(usize, usize, u16, u16)>,
}

impl Match {
    pub fn share(&self) -> f64 {
        self.same as f64 / self.cells.max(1) as f64
    }
}

pub fn cross_check(layout: &Layout, bytes: &[u8], ucb: &[u8]) -> Option<Match> {
    let cells = GRID_COLUMNS * GRID_ROWS;
    if ucb.len() != cells * crate::document::ucb::RECORD {
        return None;
    }
    let grid = rasterise(layout, bytes);
    let mut same = 0u64;
    let mut open = 0u64;
    let mut first = None;
    for index in 0..cells {
        let word = rdr::u32_at(ucb, index * crate::document::ucb::RECORD + 8).unwrap_or(0);
        let actual = (word & 0xffff) as u16;
        if word == 0 {
            open += 1;
        }
        if actual == grid.ids[index] {
            same += 1;
        } else if first.is_none() {
            first = Some((
                index % GRID_COLUMNS,
                index / GRID_COLUMNS,
                actual,
                grid.ids[index],
            ));
        }
    }
    Some(Match {
        cells: cells as u64,
        same,
        open,
        painted: grid.painted,
        clipped: grid.outside,
        underlay: grid.underlay,
        first,
    })
}

pub fn area_image(layout: &Layout, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>, String)> {
    let index = layout
        .masks
        .iter()
        .enumerate()
        .filter(|(_, mask)| {
            let ratio = mask.marked as f64 / mask.cells.max(1) as f64;
            (0.2..=0.6).contains(&ratio)
        })
        .max_by_key(|(_, mask)| mask.cells)
        .or_else(|| {
            layout
                .masks
                .iter()
                .enumerate()
                .max_by_key(|(_, mask)| mask.marked)
        })
        .map(|(index, _)| index)?;
    let mask = layout.masks[index];
    let width = (mask.rect[2] - mask.rect[0] + 1).max(1) as usize;
    let height = (mask.rect[3] - mask.rect[1] + 1).max(1) as usize;
    let step = width.max(height).div_ceil(800).max(1);
    let out_width = width.div_ceil(step) as u32;
    let out_height = height.div_ceil(step) as u32;
    let mut raster = Raster::filled(out_width, out_height, [10, 12, 18, 255]);
    let hue = area_hue(index as u32);
    for row in 0..height {
        let py = (row / step) as u32;
        for column in 0..width {
            let px = (column / step) as u32;
            let word = rdr::u32_at(bytes, mask.data + (row * width + column) * 4).unwrap_or(0);
            let color = if word >> 16 == 0x6641 {
                hsv(hue, 0.55, 0.98)
            } else {
                hsv(hue, 0.55, 0.16)
            };
            raster.blend(px, py, [color[0], color[1], color[2], 255]);
        }
    }
    let area = layout
        .area_name(&mask)
        .map(|name| name.to_string())
        .unwrap_or_else(|| "unnamed".to_string());
    Some((
        out_width,
        out_height,
        raster.rgba,
        format!(
            "Area mask #{index} of {} — {area}: cell rect ({}, {})..({}, {}), world box ({:.0}, {:.0})..({:.0}, {:.0}). Bright cells carry 0x6641 (inside the area), dark cells 0x6640. The paired .ftx and .mpd files hold the pixels; open the folder next to Field.ufb to render the textured scene.",
            layout.masks.len(),
            mask.rect[0],
            mask.rect[1],
            mask.rect[2],
            mask.rect[3],
            mask.world[0],
            mask.world[2],
            mask.world[3],
            mask.world[5]
        ),
    ))
}
