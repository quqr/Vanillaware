use serde::Serialize;
use std::path::Path;

use super::super::rdr;
use super::super::resolve::Resolver;
use super::{read_counts, read_offsets, MAX_RECORDS, SEGMENTS_AT};
use crate::primitives::{FileGraphDto, GraphEdgeDto, GraphNodeDto};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BbsObjectDto {
    pub mbs: u32,
    pub ftx: u32,
    pub kind: u32,
    pub group: u32,
    pub pos: [f32; 3],
    pub rot: f32,
    pub scale: [f32; 2],
    pub color: u32,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BbsZoneDto {
    pub id: u32,
    pub quad: [[f32; 2]; 4],
    pub dist: f32,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BbsRouteDto {
    pub slot: u16,
    pub local: u16,
    pub pos: [f32; 3],
    pub kind: u32,
    pub next: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BbsLayoutDto {
    pub bbox: [f32; 4],
    pub counts: [u32; 8],
    pub mbs_names: Vec<String>,
    pub ftx_names: Vec<String>,
    pub objects: Vec<BbsObjectDto>,
    pub zones: Vec<BbsZoneDto>,
    pub routes: Vec<BbsRouteDto>,
}

pub fn layout(bytes: &[u8]) -> BbsLayoutDto {
    let counts = if bytes.len() >= SEGMENTS_AT {
        read_counts(bytes)
    } else {
        [0; 8]
    };
    let offsets = if bytes.len() >= SEGMENTS_AT {
        read_offsets(bytes)
    } else {
        [0; 9]
    };
    let bbox = std::array::from_fn(|index| raw_f32(bytes, 0x40 + index * 4));

    let mbs_names = names(bytes, offsets[0], counts[0]);
    let ftx_names = names(bytes, offsets[1], counts[1]);

    let mut objects = Vec::new();
    for index in 0..counts[3].min(MAX_RECORDS) {
        let at = offsets[3] as usize + index as usize * 0x48;
        if at + 0x48 > bytes.len() {
            break;
        }
        objects.push(BbsObjectDto {
            mbs: rdr::u16_at(bytes, at).unwrap_or(0) as u32,
            ftx: rdr::u16_at(bytes, at + 2).unwrap_or(0) as u32,
            kind: rdr::u16_at(bytes, at + 4).unwrap_or(0) as u32,
            group: rdr::u16_at(bytes, at + 6).unwrap_or(0) as u32,
            pos: [
                raw_f32(bytes, at + 8),
                raw_f32(bytes, at + 12),
                raw_f32(bytes, at + 16),
            ],
            rot: raw_f32(bytes, at + 0x1c),
            scale: [raw_f32(bytes, at + 0x20), raw_f32(bytes, at + 0x24)],
            color: rdr::u32_at(bytes, at + 0x2c).unwrap_or(0),
            id: rdr::u32_at(bytes, at + 0x44).unwrap_or(0),
        });
    }

    let mut zones = Vec::new();
    for index in 0..counts[4].min(MAX_RECORDS) {
        let at = offsets[4] as usize + index as usize * 0x6c;
        if at + 0x6c > bytes.len() {
            break;
        }
        let mut quad = [[0.0f32; 2]; 4];
        for (corner, point) in quad.iter_mut().enumerate() {
            *point = [
                raw_f32(bytes, at + 4 + corner * 8),
                raw_f32(bytes, at + 8 + corner * 8),
            ];
        }
        zones.push(BbsZoneDto {
            id: rdr::u32_at(bytes, at).unwrap_or(0),
            quad,
            dist: raw_f32(bytes, at + 0x68),
        });
    }

    let mut routes = Vec::new();
    for index in 0..counts[6].min(MAX_RECORDS) {
        let at = offsets[6] as usize + index as usize * 0x18;
        if at + 0x18 > bytes.len() {
            break;
        }
        routes.push(BbsRouteDto {
            slot: rdr::u16_at(bytes, at).unwrap_or(0),
            local: rdr::u16_at(bytes, at + 2).unwrap_or(0),
            pos: [
                raw_f32(bytes, at + 4),
                raw_f32(bytes, at + 8),
                raw_f32(bytes, at + 12),
            ],
            kind: rdr::u32_at(bytes, at + 0x10).unwrap_or(0),
            next: rdr::u32_at(bytes, at + 0x14).unwrap_or(0),
        });
    }

    BbsLayoutDto {
        bbox,
        counts,
        mbs_names,
        ftx_names,
        objects,
        zones,
        routes,
    }
}

pub(crate) fn names(bytes: &[u8], offset: u64, count: u32) -> Vec<String> {
    let mut out = Vec::new();
    for index in 0..count.min(MAX_RECORDS) {
        let at = offset as usize + index as usize * 32;
        let Some(raw) = bytes.get(at..at + 32) else {
            break;
        };
        out.push(slot_utf8(raw));
    }
    out
}

pub(crate) fn raw_f32(bytes: &[u8], at: usize) -> f32 {
    rdr::f32_at(bytes, at).unwrap_or(0.0)
}

pub(crate) fn slot_utf8(raw: &[u8]) -> String {
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

pub(crate) fn f32_at(bytes: &[u8], at: usize) -> String {
    rdr::f32_at(bytes, at)
        .map(|value| format!("{value:.4}"))
        .unwrap_or_else(|| "—".into())
}

pub(crate) fn f32s(bytes: &[u8], at: usize, count: usize) -> String {
    (0..count)
        .map(|index| f32_at(bytes, at + index * 4))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn quad(bytes: &[u8], at: usize) -> String {
    let mut parts = Vec::with_capacity(4);
    for index in 0..4 {
        let offset = at + index * 8;
        parts.push(format!(
            "({}, {})",
            f32_at(bytes, offset),
            f32_at(bytes, offset + 4)
        ));
    }
    parts.join(" ")
}

pub(crate) fn hex32(bytes: &[u8], at: usize) -> String {
    rdr::u32_at(bytes, at)
        .map(|value| format!("0x{value:08x}"))
        .unwrap_or_else(|| "—".into())
}

pub fn graph(bytes: &[u8], path: &Path) -> FileGraphDto {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut resolver = Resolver::new(base);

    let mut nodes = vec![GraphNodeDto {
        id: 0,
        label: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "BBS".into()),
        kind: "file".into(),
        detail: Some(format!("{} bytes", bytes.len())),
        path: Some(path.to_string_lossy().into_owned()),
        offset: None,
        status: None,
    }];
    let mut edges = Vec::new();

    let layout = layout(bytes);

    for (names, role, label) in [
        (&layout.mbs_names, "model", "model"),
        (&layout.ftx_names, "texture", "texture"),
    ] {
        for name in names {
            if name.is_empty() {
                continue;
            }
            let (resolved, ok) = resolver.resolve(name);
            let id = nodes.len() as u32;
            nodes.push(GraphNodeDto {
                id,
                label: name.clone(),
                kind: "external".into(),
                detail: Some(role.into()),
                path: Some(resolved.to_string_lossy().into_owned()),
                offset: None,
                status: Some(if ok { "resolved" } else { "missing" }.into()),
            });
            edges.push(GraphEdgeDto {
                from: 0,
                to: id,
                label: label.into(),
            });
        }
    }

    FileGraphDto {
        nodes,
        edges,
        truncated: layout.counts[0] > MAX_RECORDS || layout.counts[1] > MAX_RECORDS,
    }
}
