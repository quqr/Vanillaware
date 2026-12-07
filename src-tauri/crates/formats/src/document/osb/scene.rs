use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::super::{fmd, rdr, text};
use super::{
    node_name, ANIME_COMMON, BODY_PREFIX, MAX_CHILDREN, MAX_DEPTH, MODEL_COMMON, NODE_HEADER,
};
use crate::primitives::{identity, VizNodeDto, VizReferenceDto, VizSceneDto};

pub fn resources(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < 0x18 {
        return Vec::new();
    }
    let count = rdr::u32_at(bytes, 0x10).unwrap_or(0);
    let pool_end = rdr::u32_at(bytes, 0x14).unwrap_or(0);
    let mut out = Vec::new();
    for index in 0..count.min(4096) {
        let Some(start_off) = rdr::u32_at(bytes, 0x18 + index as usize * 4) else {
            break;
        };
        let start = 0x10usize + start_off as usize;
        let end = if index + 1 < count {
            rdr::u32_at(bytes, 0x18 + (index as usize + 1) * 4)
                .map(|next| 0x10usize + next as usize)
                .unwrap_or(bytes.len())
        } else {
            0x10usize + pool_end as usize
        };
        let end = end.min(bytes.len());
        let Some(raw) = bytes.get(start..end) else {
            break;
        };
        out.push(text::sjis_slot(raw));
    }
    out
}

struct SceneBudget {
    vertices: usize,
    indices: usize,
    truncated: bool,
}

struct FmdInstance {
    mesh_ids: Vec<u32>,
    names: Vec<String>,
}

pub fn scene(bytes: &[u8], osb_path: &Path) -> VizSceneDto {
    let resources = resources(bytes);
    let base = osb_path.parent().unwrap_or_else(|| Path::new("."));
    let resolved: Vec<(String, PathBuf, bool)> = resources
        .iter()
        .map(|rel| {
            let path = resolve_resource(base, rel);
            let status = path.is_file();
            (rel.clone(), path, status)
        })
        .collect();

    let mut nodes = vec![VizNodeDto {
        id: 0,
        parent: None,
        name: osb_path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "OSB".into()),
        kind: "group".into(),
        transform: identity(),
        mesh: None,
        mesh_ref: None,
        reference: None,
    }];
    let mut references = Vec::new();
    let mut fmd_cache: HashMap<PathBuf, FmdInstance> = HashMap::new();
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut budget = SceneBudget {
        vertices: 0,
        indices: 0,
        truncated: false,
    };

    if bytes.len() >= 0x18 {
        let pool_end = rdr::u32_at(bytes, 0x14).unwrap_or(0) as usize;
        let start = 0x10 + pool_end;
        collect_scene(
            bytes,
            start,
            bytes.len(),
            0,
            0,
            &resolved,
            &mut fmd_cache,
            &mut nodes,
            &mut references,
            &mut bounds,
            &mut budget,
        );
    }

    VizSceneDto {
        bounds: if bounds[0].is_finite() {
            bounds
        } else {
            [0.0; 6]
        },
        nodes,
        references,
        truncated: budget.truncated,
    }
}

fn resolve_resource(base: &Path, rel: &str) -> PathBuf {
    let mut candidates = vec![base.join(rel)];
    if let Some(parent) = base.parent() {
        candidates.push(parent.join(rel));
        if let Some(grand) = parent.parent() {
            candidates.push(grand.join(rel));
        }
    }
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .unwrap_or_else(|| base.join(rel))
}

#[allow(clippy::too_many_arguments)]
fn collect_scene(
    bytes: &[u8],
    offset: usize,
    end: usize,
    depth: usize,
    parent: u32,
    resources: &[(String, PathBuf, bool)],
    fmd_cache: &mut HashMap<PathBuf, FmdInstance>,
    nodes: &mut Vec<VizNodeDto>,
    references: &mut Vec<VizReferenceDto>,
    bounds: &mut [f32; 6],
    budget: &mut SceneBudget,
) -> usize {
    if depth >= MAX_DEPTH || offset + NODE_HEADER > end {
        return end;
    }
    let type_id = rdr::u32_at(bytes, offset).unwrap_or(0);
    let body_size = rdr::u32_at(bytes, offset + 4).unwrap_or(0) as usize;
    let child_count = rdr::u32_at(bytes, offset + 8).unwrap_or(0);
    let body_start = offset + NODE_HEADER;
    if body_start + body_size > end {
        return end;
    }
    let body = &bytes[body_start..body_start + body_size];

    let caption = body.get(0..0x40).map(text::sjis_slot).unwrap_or_default();
    let label = body
        .get(0x40..0x50)
        .map(text::sjis_slot)
        .unwrap_or_default();
    let type_name = node_name(type_id);
    let title = if !caption.is_empty() {
        caption
    } else if !label.is_empty() {
        label
    } else {
        type_name.to_string()
    };

    let (transform, placement) = match type_id {
        9 => node_placement(body, MODEL_COMMON),
        11 => node_placement(body, ANIME_COMMON),
        _ => (identity(), None),
    };

    let node_id = nodes.len() as u32;
    nodes.push(VizNodeDto {
        id: node_id,
        parent: Some(parent),
        name: format!("{type_name} · {title}"),
        kind: "group".into(),
        transform,
        mesh: None,
        mesh_ref: None,
        reference: None,
    });

    if let Some(matrix) = placement {
        expand_point(bounds, [matrix[12], matrix[13], matrix[14]]);
    }

    if type_id == 9 {
        let fmd_id = rdr::u16_at(body, BODY_PREFIX).unwrap_or(0) as usize;
        let ftx_id = rdr::u16_at(body, BODY_PREFIX + 2).unwrap_or(0) as usize;
        add_reference(resources, fmd_id, "model", node_id, nodes, references);
        add_reference(resources, ftx_id, "texture", node_id, nodes, references);
        if let Some((_, path, true)) = resources.get(fmd_id) {
            attach_model_meshes(path, placement, node_id, fmd_cache, nodes, bounds, budget);
        }
    } else if type_id == 11 {
        let fsb_id = rdr::u16_at(body, BODY_PREFIX + 4).unwrap_or(0) as usize;
        add_reference(resources, fsb_id, "animation", node_id, nodes, references);
    }

    let mut cursor = body_start + body_size;
    for _ in 0..child_count.min(MAX_CHILDREN) {
        cursor = collect_scene(
            bytes,
            cursor,
            end,
            depth + 1,
            node_id,
            resources,
            fmd_cache,
            nodes,
            references,
            bounds,
            budget,
        );
    }
    cursor
}

#[allow(clippy::too_many_arguments)]
fn attach_model_meshes(
    path: &Path,
    placement: Option<[f32; 16]>,
    parent: u32,
    fmd_cache: &mut HashMap<PathBuf, FmdInstance>,
    nodes: &mut Vec<VizNodeDto>,
    bounds: &mut [f32; 6],
    budget: &mut SceneBudget,
) {
    if let Some(cached) = fmd_cache.get(path) {
        for (name, source_id) in cached.names.iter().zip(cached.mesh_ids.iter()) {
            let mesh_bounds = nodes
                .get(*source_id as usize)
                .and_then(|node| node.mesh.as_ref())
                .map(|mesh| mesh.bounds);
            if let (Some(matrix), Some(mesh_bounds)) = (placement, mesh_bounds) {
                expand_mesh(bounds, &mesh_bounds, matrix);
            }
            nodes.push(VizNodeDto {
                id: nodes.len() as u32,
                parent: Some(parent),
                name: name.clone(),
                kind: "mesh".into(),
                transform: identity(),
                mesh: None,
                mesh_ref: Some(*source_id),
                reference: None,
            });
        }
        return;
    }

    let Ok(data) = std::fs::read(path) else {
        return;
    };
    let Ok(scene) = fmd::mesh_scene(&data) else {
        return;
    };
    if scene.truncated {
        budget.truncated = true;
    }

    let mut instance = FmdInstance {
        mesh_ids: Vec::new(),
        names: Vec::new(),
    };
    for mesh_node in scene.nodes.into_iter().skip(1) {
        let Some(mesh) = mesh_node.mesh else {
            continue;
        };
        if budget.vertices + mesh.positions.len() / 3 > 600_000
            || budget.indices + mesh.indices.len() > 2_000_000
        {
            budget.truncated = true;
            break;
        }
        budget.vertices += mesh.positions.len() / 3;
        budget.indices += mesh.indices.len();
        if let Some(matrix) = placement {
            expand_mesh(bounds, &mesh.bounds, matrix);
        }
        let id = nodes.len() as u32;
        instance.mesh_ids.push(id);
        instance.names.push(mesh_node.name.clone());
        nodes.push(VizNodeDto {
            id,
            parent: Some(parent),
            name: mesh_node.name,
            kind: "mesh".into(),
            transform: identity(),
            mesh: Some(mesh),
            mesh_ref: None,
            reference: None,
        });
    }

    fmd_cache.insert(path.to_path_buf(), instance);
}

fn add_reference(
    resources: &[(String, PathBuf, bool)],
    index: usize,
    role: &str,
    parent: u32,
    nodes: &mut Vec<VizNodeDto>,
    references: &mut Vec<VizReferenceDto>,
) {
    let Some((rel, path, status)) = resources.get(index) else {
        return;
    };
    let reference = VizReferenceDto {
        path: path.to_string_lossy().into_owned(),
        ext: rel
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase(),
        role: role.to_string(),
        status: if *status {
            "resolved".into()
        } else {
            "missing".into()
        },
    };
    references.push(reference.clone());
    nodes.push(VizNodeDto {
        id: nodes.len() as u32,
        parent: Some(parent),
        name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
        kind: "reference".into(),
        transform: identity(),
        mesh: None,
        mesh_ref: None,
        reference: Some(reference),
    });
}

fn node_placement(body: &[u8], common: usize) -> ([f32; 16], Option<[f32; 16]>) {
    if body.len() < common + 0x46 {
        return (identity(), None);
    }
    let origin = [
        raw_f32(body, common + 0x12),
        raw_f32(body, common + 0x16),
        raw_f32(body, common + 0x1a),
    ];
    let scale = [
        raw_f32(body, common + 0x2e),
        raw_f32(body, common + 0x32),
        raw_f32(body, common + 0x36),
    ];
    let rotate = [
        raw_f32(body, common + 0x3a),
        raw_f32(body, common + 0x3e),
        raw_f32(body, common + 0x42),
    ];
    let matrix = trs(origin, scale, rotate);
    (matrix, Some(matrix))
}

fn trs(origin: [f32; 3], scale: [f32; 3], rotate: [f32; 3]) -> [f32; 16] {
    let (sx, cx) = rotate[0].to_radians().sin_cos();
    let (sy, cy) = rotate[1].to_radians().sin_cos();
    let (sz, cz) = rotate[2].to_radians().sin_cos();
    [
        cz * cy * scale[0],
        sz * cy * scale[0],
        -sy * scale[0],
        0.0,
        (cz * sy * sx - sz * cx) * scale[1],
        (sz * sy * sx + cz * cx) * scale[1],
        cy * sx * scale[1],
        0.0,
        (cz * sy * cx + sz * sx) * scale[2],
        (sz * sy * cx - cz * sx) * scale[2],
        cy * cx * scale[2],
        0.0,
        origin[0],
        origin[1],
        origin[2],
        1.0,
    ]
}

fn expand_point(bounds: &mut [f32; 6], point: [f32; 3]) {
    bounds[0] = bounds[0].min(point[0]);
    bounds[1] = bounds[1].min(point[1]);
    bounds[2] = bounds[2].min(point[2]);
    bounds[3] = bounds[3].max(point[0]);
    bounds[4] = bounds[4].max(point[1]);
    bounds[5] = bounds[5].max(point[2]);
}

fn transform_point(matrix: &[f32; 16], point: [f32; 3]) -> [f32; 3] {
    [
        matrix[0] * point[0] + matrix[4] * point[1] + matrix[8] * point[2] + matrix[12],
        matrix[1] * point[0] + matrix[5] * point[1] + matrix[9] * point[2] + matrix[13],
        matrix[2] * point[0] + matrix[6] * point[1] + matrix[10] * point[2] + matrix[14],
    ]
}

fn expand_mesh(bounds: &mut [f32; 6], mesh: &[f32; 6], matrix: [f32; 16]) {
    for corner in 0..8 {
        let x = if corner & 1 == 0 { mesh[0] } else { mesh[3] };
        let y = if corner & 2 == 0 { mesh[1] } else { mesh[4] };
        let z = if corner & 4 == 0 { mesh[2] } else { mesh[5] };
        expand_point(bounds, transform_point(&matrix, [x, y, z]));
    }
}

fn raw_f32(bytes: &[u8], at: usize) -> f32 {
    rdr::f32_at(bytes, at).unwrap_or(0.0)
}
