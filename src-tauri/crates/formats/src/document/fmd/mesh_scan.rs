use crate::document::fmd::chunks::{material_table, Material, NO_MATERIAL};
use crate::document::fmd::cursor::Cursor;
use crate::document::rdr;
use crate::document::text;
use crate::primitives::{identity, VizMeshDto, VizNodeDto, VizSceneDto, VizSubRangeDto};

pub(crate) const MAX_ITEMS: u32 = 4096;

const ATTR_STREAMS: [(usize, AttrRule); 6] = [
    (12, AttrRule::Fixed),
    (12, AttrRule::Fixed),
    (4, AttrRule::Fixed),
    (8, AttrRule::Fixed),
    (2, AttrRule::U16),
    (4, AttrRule::U32I),
];

const ATTR_UV: usize = 3;

#[derive(Clone, Copy)]
pub(crate) enum AttrRule {
    Fixed,
    U16,
    U32I,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SubRange {
    pub(crate) start: u32,
    pub(crate) tri: u32,
    pub(crate) material: i32,
}

pub fn mesh_scene(bytes: &[u8]) -> Result<VizSceneDto, String> {
    let materials = material_table(bytes);
    let mut nodes = vec![VizNodeDto {
        id: 0,
        parent: None,
        name: "FMD".into(),
        kind: "group".into(),
        transform: identity(),
        mesh: None,
        mesh_ref: None,
        reference: None,
    }];
    let mut scene_bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut truncated = false;

    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let size = rdr::u32_at(bytes, pos + 4).unwrap_or(0) as usize;
        if size < 8 || pos + size > bytes.len() {
            break;
        }
        if tag == b"MESH" {
            collect_meshes(
                bytes,
                pos + 8,
                pos + size,
                &materials,
                &mut nodes,
                &mut scene_bounds,
                &mut truncated,
            )?;
        }
        pos += size;
    }

    let bounds = if nodes.len() > 1 && scene_bounds[0].is_finite() {
        scene_bounds
    } else {
        [0.0; 6]
    };
    Ok(VizSceneDto {
        bounds,
        nodes,
        references: Vec::new(),
        truncated,
    })
}

fn collect_meshes(
    bytes: &[u8],
    start: usize,
    end: usize,
    materials: &[Material],
    nodes: &mut Vec<VizNodeDto>,
    scene_bounds: &mut [f32; 6],
    truncated: &mut bool,
) -> Result<(), String> {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(mesh_count) = cur.u32() else {
        return Ok(());
    };

    for index in 0..mesh_count.min(MAX_ITEMS) {
        if !probe_header(bytes, cur.pos, end) {
            let Some(next) = resync(bytes, cur.pos, end) else {
                break;
            };
            cur.pos = next;
        }

        let Some(name_len) = cur.u32() else { break };
        if name_len == 0 || name_len > 0x400 {
            break;
        }
        let Some(name_raw) = cur.take(name_len as usize) else {
            break;
        };
        let (Some(_a), Some(_parent), Some(_skinned), Some(sub_count), Some(vtx_total)) =
            (cur.i32(), cur.i32(), cur.i32(), cur.i32(), cur.i32())
        else {
            break;
        };
        if cur.f32s(11).is_none() || !(1..=0x400).contains(&sub_count) {
            break;
        }

        let Some((after_subs, ranges)) = skip_subs(bytes, cur.pos, end, sub_count) else {
            let Some(next) = resync(bytes, cur.pos, end) else {
                break;
            };
            cur.pos = next;
            continue;
        };
        cur.pos = after_subs;
        let tri_total: u64 = ranges.iter().map(|range| range.tri as u64).sum();

        let mut positions = Vec::new();
        let mut uvs = Vec::new();
        let mut vtx_count = 0u32;
        if vtx_total != 0 || tri_total != 0 {
            if cur.align16().is_none() {
                break;
            }
            let Some(count) = cur.u32() else { break };
            vtx_count = count;
            let byte_len = count as usize * 12;
            let Some(raw) = bytes.get(cur.pos..cur.pos + byte_len) else {
                break;
            };
            positions = raw
                .chunks_exact(4)
                .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                .collect();
            if cur.skip(byte_len).is_none() {
                break;
            }

            let mut stream_ok = true;
            for (index, (stride, rule)) in ATTR_STREAMS.iter().enumerate() {
                if !stream_ok || cur.align16().is_none() {
                    stream_ok = false;
                    break;
                }
                let Some(n) = cur.u32() else {
                    stream_ok = false;
                    break;
                };
                let payload = stream_payload(n, *stride, *rule);
                if index == ATTR_UV {
                    let Some(raw) = cur.take(payload) else {
                        stream_ok = false;
                        break;
                    };
                    if n == vtx_count {
                        uvs = raw
                            .chunks_exact(4)
                            .map(|chunk| {
                                f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                            })
                            .collect();
                    }
                } else if cur.skip(payload).is_none() {
                    stream_ok = false;
                    break;
                }
            }
            if !stream_ok || cur.align16().is_none() {
                break;
            }
        }

        if positions.is_empty() {
            continue;
        }

        let mut indices = Vec::new();
        let mut sub_ranges = Vec::new();
        for range in ranges {
            let count = range.tri * 3;
            if count == 0 || range.start + count > vtx_count {
                continue;
            }
            let material = usize::try_from(range.material)
                .ok()
                .and_then(|index| materials.get(index))
                .copied()
                .unwrap_or(NO_MATERIAL);
            if material.page < 0 && material.rgba[3] == 0 {
                continue;
            }
            sub_ranges.push(VizSubRangeDto {
                start: range.start,
                count,
                material: range.material,
                page: material.page,
                rgba: material.rgba,
                tex_ref: material.tex_ref,
            });
            for vertex in range.start..range.start + count {
                indices.push(vertex);
            }
        }
        if indices.is_empty() {
            continue;
        }

        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for point in positions.chunks_exact(3) {
            bounds[0] = bounds[0].min(point[0]);
            bounds[1] = bounds[1].min(point[1]);
            bounds[2] = bounds[2].min(point[2]);
            bounds[3] = bounds[3].max(point[0]);
            bounds[4] = bounds[4].max(point[1]);
            bounds[5] = bounds[5].max(point[2]);
        }
        if bounds[0].is_finite() {
            scene_bounds[0] = scene_bounds[0].min(bounds[0]);
            scene_bounds[1] = scene_bounds[1].min(bounds[1]);
            scene_bounds[2] = scene_bounds[2].min(bounds[2]);
            scene_bounds[3] = scene_bounds[3].max(bounds[3]);
            scene_bounds[4] = scene_bounds[4].max(bounds[4]);
            scene_bounds[5] = scene_bounds[5].max(bounds[5]);
        }

        let name = text::utf8_or_sjis(name_raw);
        nodes.push(VizNodeDto {
            id: nodes.len() as u32,
            parent: Some(0),
            name: if name.is_empty() {
                format!("mesh[{index}]")
            } else {
                name
            },
            kind: "mesh".into(),
            transform: identity(),
            mesh: Some(VizMeshDto {
                positions,
                indices,
                uvs,
                bounds,
                sub_ranges,
            }),
            mesh_ref: None,
            reference: None,
        });

        const MAX_VERTICES: usize = 600_000;
        const MAX_INDICES: usize = 2_000_000;
        let vertices: usize = nodes
            .iter()
            .filter_map(|node| node.mesh.as_ref())
            .map(|mesh| mesh.positions.len() / 3)
            .sum();
        let indices: usize = nodes
            .iter()
            .filter_map(|node| node.mesh.as_ref())
            .map(|mesh| mesh.indices.len())
            .sum();
        if vertices > MAX_VERTICES || indices > MAX_INDICES {
            *truncated = true;
            break;
        }
    }
    Ok(())
}

pub(crate) fn stream_payload(n: u32, stride: usize, rule: AttrRule) -> usize {
    match rule {
        AttrRule::Fixed => n as usize * stride,
        AttrRule::U16 => {
            if n == 0 {
                0
            } else {
                ((n as usize * 2 - 2) & !7) + 8
            }
        }
        AttrRule::U32I => {
            if n == 0 {
                0
            } else {
                ((n as usize - 1) & !3) + 4
            }
        }
    }
}

pub(crate) fn skip_subs(
    bytes: &[u8],
    mut pos: usize,
    end: usize,
    sub_count: i32,
) -> Option<(usize, Vec<SubRange>)> {
    if sub_count < 0 {
        return None;
    }
    let mut ranges = Vec::new();
    for _ in 0..sub_count {
        if pos + 52 > end {
            return None;
        }
        let material = rdr::i32_at(bytes, pos)?;
        let leaf_count = rdr::u32_at(bytes, pos + 48)?;
        pos += 52;
        if leaf_count > 0x4000 {
            return None;
        }
        for _ in 0..leaf_count {
            if pos + 44 + 8 > end {
                return None;
            }
            pos += 44;
            let n = rdr::u32_at(bytes, pos)?;
            let _skip = rdr::u32_at(bytes, pos + 4)?;
            if n > 0x1000 {
                return None;
            }
            let leaf_size = 4 * n as usize + 24;
            if pos + leaf_size > end {
                return None;
            }
            let tri = rdr::u32_at(bytes, pos + leaf_size - 12)? & 0xffff;
            let start = rdr::u32_at(bytes, pos + leaf_size - 8)?;
            if tri > 0 {
                ranges.push(SubRange {
                    start,
                    tri,
                    material,
                });
            }
            pos += leaf_size;
        }
    }
    Some((pos, ranges))
}

pub(crate) fn probe_header(bytes: &[u8], q: usize, end: usize) -> bool {
    if q + 4 > end {
        return false;
    }
    let Some(name_len) = rdr::u32_at(bytes, q) else {
        return false;
    };
    if !(1..=0x40).contains(&name_len) {
        return false;
    }
    let Some(raw) = bytes.get(q + 4..q + 4 + name_len as usize) else {
        return false;
    };
    let name = &raw[..raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len())];
    if name.is_empty() || name.iter().any(|&byte| byte < 0x20) {
        return false;
    }

    let p = q + 4 + name_len as usize;
    if p + 20 + 44 + 52 > end {
        return false;
    }
    let (Some(parent), Some(sub_count), Some(vtx_total)) = (
        rdr::i32_at(bytes, p + 4),
        rdr::i32_at(bytes, p + 12),
        rdr::i32_at(bytes, p + 16),
    ) else {
        return false;
    };
    if !(1..=0x400).contains(&sub_count)
        || !(0..50_000_000).contains(&vtx_total)
        || !(-1..0x100000).contains(&parent)
    {
        return false;
    }
    skip_subs(bytes, p + 64, end, sub_count).is_some()
}

pub(crate) fn resync(bytes: &[u8], from: usize, end: usize) -> Option<usize> {
    let limit = end.min(from.saturating_add(0x200000));
    let mut q = crate::document::fmd::cursor::align16(from + 1);
    while q < limit {
        if probe_header(bytes, q, end) {
            return Some(q);
        }
        q = crate::document::fmd::cursor::align16(q + 1);
    }
    None
}
