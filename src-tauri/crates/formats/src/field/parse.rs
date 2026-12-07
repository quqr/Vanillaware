use crate::document::rdr;

use super::types::{
    Counts, Derived, Ext, FRecord, GroundQuad, GroupBlock, Layer, Layout, Mask, Pair, Record,
    Vertex, EXT, GROUP_COLOUR, GROUP_ENTRY, GROUP_HEAD, GROUP_PLACE, GROUP_QUAD, GROUP_TAIL, HEAD,
    LAYER, MASK_HEAD, PANEL, RECORD_HEAD, TERRAIN_CELL, VERTEX,
};

pub fn record_size(bytes: &[u8], at: usize) -> Option<(usize, usize, usize, usize)> {
    let layers = rdr::u16_at(bytes, at + 0x20)? as usize;
    let ext = rdr::u8_at(bytes, at + 0x22)? as usize;
    let groups = rdr::u8_at(bytes, at + 0x23)? as usize;
    let mut cursor = at + RECORD_HEAD + layers * LAYER + ext * EXT;
    for _ in 0..groups {
        let count = rdr::u8_at(bytes, cursor + 3)? as usize;
        cursor += GROUP_HEAD + count * GROUP_ENTRY;
    }
    Some((cursor - at, layers, ext, groups))
}

pub fn parse(bytes: &[u8]) -> Option<Layout> {
    if bytes.len() < HEAD {
        return None;
    }
    let counts = Counts {
        records: rdr::u32_at(bytes, 0x40)?,
        group_blocks: rdr::u32_at(bytes, 0x44).unwrap_or(0),
        objects: rdr::u32_at(bytes, 0x48).unwrap_or(0),
        model_objects: rdr::u32_at(bytes, 0x4c).unwrap_or(0),
        panel_objects: rdr::u32_at(bytes, 0x50).unwrap_or(0),
        masks: rdr::u32_at(bytes, 0x54).unwrap_or(0),
        f_records: rdr::u32_at(bytes, 0x58).unwrap_or(0),
        words: rdr::u32_at(bytes, 0x5c).unwrap_or(0),
        pairs: rdr::u32_at(bytes, 0x60).unwrap_or(0),
        samples: rdr::u32_at(bytes, 0x64).unwrap_or(0),
        groups: rdr::u32_at(bytes, 0x68).unwrap_or(0),
        names: rdr::u32_at(bytes, 0x6c).unwrap_or(0),
    };

    let mut cursor = HEAD;
    let mut derived = Derived::default();
    let mut records = Vec::with_capacity(counts.records as usize);
    for index in 0..counts.records as usize {
        let layers_count = rdr::u16_at(bytes, cursor + 0x20)? as usize;
        let ext_count = rdr::u8_at(bytes, cursor + 0x22)? as usize;
        let group_count = rdr::u8_at(bytes, cursor + 0x23)? as usize;
        let body = cursor + RECORD_HEAD;
        let ext_at = body + layers_count * LAYER;
        let groups_at = ext_at + ext_count * EXT;

        let mut layers = Vec::with_capacity(layers_count);
        for slot in 0..layers_count {
            let at = body + slot * LAYER;
            let pair = bytes.get(at + 0x39).copied().unwrap_or(0xff) as i8 as i32;
            layers.push(Layer {
                min: [
                    rdr::f32_at(bytes, at).unwrap_or(0.0),
                    rdr::f32_at(bytes, at + 4).unwrap_or(0.0),
                    rdr::f32_at(bytes, at + 8).unwrap_or(0.0),
                ],
                max: [
                    rdr::f32_at(bytes, at + 0x0c).unwrap_or(0.0),
                    rdr::f32_at(bytes, at + 0x10).unwrap_or(0.0),
                    rdr::f32_at(bytes, at + 0x14).unwrap_or(0.0),
                ],
                color: rdr::u32_at(bytes, at + 0x18).unwrap_or(0),
                fog: rdr::u32_at(bytes, at + 0x1c).unwrap_or(0),
                center_x: rdr::f32_at(bytes, at + 0x20).unwrap_or(0.0),
                center_y: rdr::f32_at(bytes, at + 0x24).unwrap_or(0.0),
                center_z: rdr::f32_at(bytes, at + 0x28).unwrap_or(0.0),
                pitch: rdr::i16_at(bytes, at + 0x2c).unwrap_or(0),
                roll: rdr::i16_at(bytes, at + 0x2e).unwrap_or(0),
                scale_x: rdr::u16_at(bytes, at + 0x30).unwrap_or(0),
                scale_y: rdr::u16_at(bytes, at + 0x32).unwrap_or(0),
                flags: rdr::u16_at(bytes, at + 0x34).unwrap_or(0),
                ext: rdr::u8_at(bytes, at + 0x36).unwrap_or(0),
                band: rdr::u8_at(bytes, at + 0x37).unwrap_or(0),
                slot: rdr::u8_at(bytes, at + 0x38).unwrap_or(0),
                angle: rdr::u16_at(bytes, at + 0x3c).unwrap_or(0),
                panel: rdr::u16_at(bytes, at + 0x3a).unwrap_or(0) & 0x7ff,
                sample: rdr::u16_at(bytes, at + 0x3e).unwrap_or(0) & 0x7ff,
                pair,
                at,
            });
        }

        let mut groups = Vec::with_capacity(group_count);
        let mut group_cursor = groups_at;
        for _ in 0..group_count {
            let id = rdr::u16_at(bytes, group_cursor)?;
            let slot = rdr::u8_at(bytes, group_cursor + 2)?;
            let count = rdr::u8_at(bytes, group_cursor + 3)?;
            groups.push(GroupBlock {
                at: group_cursor,
                id,
                slot,
                count,
            });
            derived.group_entries += count as u64;
            group_cursor += GROUP_HEAD + count as usize * GROUP_ENTRY;
        }

        derived.layers += layers_count as u64;
        derived.ext_blocks += ext_count as u64;
        derived.group_blocks += group_count as u64;

        records.push(Record {
            index,
            at: cursor,
            size: group_cursor - cursor,
            min: [
                rdr::f32_at(bytes, cursor).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 4).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 8).unwrap_or(0.0),
            ],
            max: [
                rdr::f32_at(bytes, cursor + 0x0c).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x10).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x14).unwrap_or(0.0),
            ],
            column: rdr::u32_at(bytes, cursor + 0x18).unwrap_or(0),
            row: rdr::u32_at(bytes, cursor + 0x1c).unwrap_or(0),
            ext_at,
            ext_count,
            groups,
            groups_at,
            layers,
        });
        cursor = group_cursor;
        if cursor > bytes.len() {
            break;
        }
    }

    let mut masks = Vec::with_capacity(counts.masks as usize);
    for _ in 0..counts.masks {
        let rect = [
            rdr::i32_at(bytes, cursor + 0x24)?,
            rdr::i32_at(bytes, cursor + 0x28)?,
            rdr::i32_at(bytes, cursor + 0x2c)?,
            rdr::i32_at(bytes, cursor + 0x30)?,
        ];
        if rect[2] < rect[0] || rect[3] < rect[1] {
            break;
        }
        let width = (rect[2] - rect[0] + 1) as usize;
        let height = (rect[3] - rect[1] + 1) as usize;
        let data = cursor + MASK_HEAD;
        let area = width * height;
        if data + area * 4 > bytes.len() {
            break;
        }
        let mut marked = 0u32;
        for cell in 0..area {
            if rdr::u32_at(bytes, data + cell * 4).unwrap_or(0) >> 16 == 0x6641 {
                marked += 1;
            }
        }
        masks.push(Mask {
            at: cursor,
            world: [
                rdr::f32_at(bytes, cursor).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 4).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 8).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x0c).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x10).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x14).unwrap_or(0.0),
            ],
            rect,
            marked,
            cells: area as u32,
            sample: rdr::u16_at(bytes, cursor + 0x34).unwrap_or(0),
            group: rdr::u16_at(bytes, cursor + 0x36).unwrap_or(0) as i16,
            flag: rdr::u16_at(bytes, cursor + 0x3a).unwrap_or(0),
            id: rdr::u16_at(bytes, cursor + 0x38).unwrap_or(0),
            data,
        });
        cursor = data + area * 4;
    }

    let mut f_records = Vec::with_capacity(counts.f_records as usize);
    for _ in 0..counts.f_records {
        if cursor + 0x18 > bytes.len() {
            break;
        }
        f_records.push(FRecord {
            at: cursor,
            rect: [
                rdr::f32_at(bytes, cursor).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 4).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 8).unwrap_or(0.0),
                rdr::f32_at(bytes, cursor + 0x0c).unwrap_or(0.0),
            ],
            tags: [
                rdr::u16_at(bytes, cursor + 0x10).unwrap_or(0),
                rdr::u16_at(bytes, cursor + 0x12).unwrap_or(0),
                rdr::u16_at(bytes, cursor + 0x14).unwrap_or(0),
                rdr::u16_at(bytes, cursor + 0x16).unwrap_or(0),
            ],
        });
        cursor += 0x18;
    }

    let mut words = Vec::with_capacity(counts.words as usize);
    for index in 0..counts.words as usize {
        words.push(rdr::u32_at(bytes, cursor + index * 4)?);
    }
    cursor += counts.words as usize * 4;

    let mut pairs = Vec::with_capacity(counts.pairs as usize);
    for _ in 0..counts.pairs {
        let Some((model, after)) = cstr(bytes, cursor) else {
            break;
        };
        let Some((texture, next)) = cstr(bytes, after) else {
            break;
        };
        pairs.push(Pair { model, texture });
        cursor = next;
    }

    let samples = take_names(bytes, counts.samples, &mut cursor);
    let group_names = take_names(bytes, counts.groups, &mut cursor);
    let names = take_names(bytes, counts.names, &mut cursor);
    let end = cursor;

    for record in &records {
        for layer in &record.layers {
            if layer.flags & 4 != 0 {
                derived.panel_layers += 1;
            } else {
                derived.model_layers += 1;
            }
        }
    }

    Some(Layout {
        counts,
        records,
        masks,
        f_records,
        words,
        pairs,
        samples,
        group_names,
        names,
        derived,
        end,
    })
}

fn take_names(bytes: &[u8], count: u32, cursor: &mut usize) -> Vec<String> {
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some((value, next)) = cstr(bytes, *cursor) else {
            break;
        };
        out.push(value);
        *cursor = next;
    }
    out
}

fn cstr(bytes: &[u8], at: usize) -> Option<(String, usize)> {
    if at >= bytes.len() {
        return None;
    }
    let rest = &bytes[at..];
    let end = rest
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(rest.len());
    Some((rdr::utf8_string(&rest[..end]), at + end + 1))
}

pub fn vertices(bytes: &[u8], at: usize, count: usize) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let base = at + index * VERTEX;
        out.push(Vertex {
            x: rdr::f32_at(bytes, base).unwrap_or(0.0),
            y: rdr::f32_at(bytes, base + 4).unwrap_or(0.0),
            color: rdr::u32_at(bytes, base + 0x0c).unwrap_or(0),
            u: rdr::f32_at(bytes, base + 0x10).unwrap_or(0.0),
            v: rdr::f32_at(bytes, base + 0x14).unwrap_or(0.0),
        });
    }
    out
}

#[derive(Clone, Copy)]
pub struct Panel {
    pub page: u16,
    pub corners: [(f32, f32); 4],
    pub uv: [(f32, f32); 4],
}

/// Placed ground pieces of a group block, in the order the file stores them.
/// The block is three parallel arrays: `count` quads of four vertices, then
/// `count` placements (each written out four times, once per vertex), then
/// `count` colour pairs, again one per vertex.
pub fn ground_quads(bytes: &[u8], block: &GroupBlock) -> Vec<GroundQuad> {
    let count = block.count as usize;
    let data = block.at + GROUP_HEAD;
    let places = data + count * GROUP_QUAD;
    let colours = data + count * GROUP_TAIL;
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let quad = data + index * GROUP_QUAD;
        let place = places + index * GROUP_PLACE;
        let colour = colours + index * GROUP_COLOUR;
        let mut corners = [(0.0f32, 0.0f32); 4];
        let mut uv = [(0.0f32, 0.0f32); 4];
        for slot in 0..4 {
            let at = quad + slot * VERTEX;
            corners[slot] = (
                rdr::f32_at(bytes, at).unwrap_or(0.0),
                rdr::f32_at(bytes, at + 4).unwrap_or(0.0),
            );
            uv[slot] = (
                rdr::f32_at(bytes, at + 0x10).unwrap_or(0.0),
                rdr::f32_at(bytes, at + 0x14).unwrap_or(0.0),
            );
        }
        out.push(GroundQuad {
            at: (
                rdr::f32_at(bytes, place).unwrap_or(0.0),
                rdr::f32_at(bytes, place + 8).unwrap_or(0.0),
            ),
            corners,
            uv,
            color: rdr::u32_at(bytes, quad + 0x0c).unwrap_or(0xffff_ffff),
            tint: rdr::u32_at(bytes, colour).unwrap_or(0xffff_ffff),
            fog: rdr::u32_at(bytes, colour + 4).unwrap_or(0x00ff_ffff),
        });
    }
    out
}

/// Ground tiles of a record, in the order the file stores them.
pub fn ext_blocks(bytes: &[u8], record: &Record) -> Vec<Ext> {
    let mut out = Vec::with_capacity(record.ext_count);
    for index in 0..record.ext_count {
        let at = record.ext_at + index * EXT;
        if at + 6 * VERTEX > bytes.len() {
            break;
        }
        let verts = vertices(bytes, at, 6);
        out.push(Ext {
            center: verts[0],
            corners: [verts[1], verts[2], verts[3], verts[4]],
        });
    }
    out
}

/// Tiles per row and per column: the record's footprint divided by 128.
pub fn ext_grid(record: &Record) -> (usize, usize) {
    let cols = ((record.max[0] - record.min[0]).abs() / TERRAIN_CELL)
        .round()
        .max(1.0) as usize;
    let rows = ((record.max[2] - record.min[2]).abs() / TERRAIN_CELL)
        .round()
        .max(1.0) as usize;
    (cols, rows)
}

/// World centre of ground tile `index`, in the record's tile.
pub fn ext_center(record: &Record, index: usize) -> (f32, f32, f32) {
    let (cols, _) = ext_grid(record);
    let column = (index % cols.max(1)) as f32;
    let row = (index / cols.max(1)) as f32;
    (
        record.min[0] + TERRAIN_CELL * 0.5 + column * TERRAIN_CELL,
        record.min[2] + TERRAIN_CELL * 0.5 + row * TERRAIN_CELL,
        0.0,
    )
}

pub fn panels(bytes: &[u8]) -> Vec<Panel> {
    if bytes.get(..4) != Some(b"MPD\0") {
        return Vec::new();
    }
    let Some(count) = rdr::u32_at(bytes, 0x14) else {
        return Vec::new();
    };
    let origin = rdr::u32_at(bytes, 8).unwrap_or(0x20) as usize;
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count as usize {
        let at = origin + index * PANEL;
        let Some(block) = bytes.get(at..at + PANEL) else {
            break;
        };
        let page = rdr::u16_at(block, 4).unwrap_or(0);
        let mut corners = [(0.0f32, 0.0f32); 4];
        let mut uv = [(0.0f32, 0.0f32); 4];
        for corner in 0..4usize {
            let base = 8 + corner * VERTEX;
            corners[corner] = (
                rdr::f32_at(block, base).unwrap_or(0.0),
                rdr::f32_at(block, base + 4).unwrap_or(0.0),
            );
            uv[corner] = (
                rdr::f32_at(block, base + 0x10).unwrap_or(0.0),
                rdr::f32_at(block, base + 0x14).unwrap_or(0.0),
            );
        }
        out.push(Panel { page, corners, uv });
    }
    out
}
