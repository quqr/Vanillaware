use crate::document::arena::Builder;
use crate::document::fmd::cursor::Cursor;
use crate::document::fmd::mesh_scan::{probe_header, resync, skip_subs, stream_payload, AttrRule};
use crate::document::text;

pub(crate) fn parse_mesh(
    builder: &mut Builder,
    parent: u32,
    bytes: &[u8],
    start: usize,
    end: usize,
) {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(mesh_count) = cur.u32() else { return };
    builder.field(parent, "meshCount", mesh_count.to_string());

    let meshes = builder.array(parent, Some("meshes"), format!("Meshes ({mesh_count})"));
    for index in 0..mesh_count.min(super::chunks::MAX_ITEMS) {
        if !probe_header(bytes, cur.pos, end) {
            let Some(next) = resync(bytes, cur.pos, end) else {
                builder.warn(format!(
                    "mesh[{index}] cannot resync to the next mesh header"
                ));
                break;
            };
            cur.pos = next;
        }

        let Some(name_len) = cur.u32() else { break };
        if name_len == 0 || name_len > 0x400 {
            builder.warn(format!("mesh[{index}] nameLen={name_len} is invalid"));
            break;
        }
        let Some(name_raw) = cur.take(name_len as usize) else {
            break;
        };
        let Some(a) = cur.i32() else { break };
        let Some(parent_joint) = cur.i32() else { break };
        let Some(skinned) = cur.i32() else { break };
        let Some(sub_count) = cur.i32() else { break };
        let Some(vtx_total) = cur.i32() else { break };
        if cur.f32s(11).is_none() {
            builder.warn(format!("mesh[{index}] bounds out of range"));
            break;
        }
        if !(1..=0x400).contains(&sub_count) {
            builder.warn(format!("mesh[{index}] subCount={sub_count} is invalid"));
            break;
        }

        let Some((after_subs, ranges)) = skip_subs(bytes, cur.pos, end, sub_count) else {
            match resync(bytes, cur.pos, end) {
                Some(next) => {
                    builder.warn(format!(
                        "mesh[{index}] sub-range or leaf out of range, resynced to {next:#x}"
                    ));
                    cur.pos = next;
                    continue;
                }
                None => {
                    builder.warn(format!(
                        "mesh[{index}] sub-range or leaf out of range, cannot resync"
                    ));
                    break;
                }
            }
        };
        cur.pos = after_subs;
        let tri_total: u64 = ranges.iter().map(|range| range.tri as u64).sum();

        let mut vertex_ok = true;
        let mut vtx_count = 0u32;
        if vtx_total != 0 || tri_total != 0 {
            if cur.align16().is_none() {
                vertex_ok = false;
            } else {
                match cur.u32() {
                    Some(value) => vtx_count = value,
                    None => vertex_ok = false,
                }
                if vertex_ok && vtx_count != vtx_total as u32 {
                    vertex_ok = false;
                }
                if vertex_ok {
                    let bytes_len = vtx_count as usize * 12;
                    vertex_ok = cur.skip(bytes_len).is_some();
                }
                for (stride, rule) in [
                    (12usize, AttrRule::Fixed),
                    (12, AttrRule::Fixed),
                    (12, AttrRule::Fixed),
                    (4, AttrRule::Fixed),
                    (8, AttrRule::Fixed),
                    (2, AttrRule::U16),
                    (4, AttrRule::U32I),
                ]
                .iter()
                .skip(1)
                {
                    if !vertex_ok || cur.align16().is_none() {
                        vertex_ok = false;
                        break;
                    }
                    let Some(n) = cur.u32() else {
                        vertex_ok = false;
                        break;
                    };
                    let payload = stream_payload(n, *stride, *rule);
                    if cur.skip(payload).is_none() {
                        vertex_ok = false;
                        break;
                    }
                }
                if vertex_ok && cur.align16().is_none() {
                    vertex_ok = false;
                }
            }
        }
        if !vertex_ok {
            builder.warn(format!("mesh[{index}] vertex stream not found"));
            break;
        }

        let key = format!("[{index}]");
        let name = text::utf8_or_sjis(name_raw);
        let node = builder.group(
            meshes,
            Some(&key),
            if name.is_empty() {
                format!("mesh[{index}]")
            } else {
                name
            },
        );
        builder.field(node, "A", a.to_string());
        builder.field(node, "parentJoint", parent_joint.to_string());
        builder.field(node, "skinned", skinned.to_string());
        builder.field(node, "subCount", sub_count.to_string());
        builder.field(node, "vtxTotal", vtx_total.to_string());
        builder.field(node, "vtxCount", vtx_count.to_string());
        builder.field(node, "triCount", tri_total.to_string());
        builder.field(node, "nonEmpty", (vtx_total != 0).to_string());
    }
    if mesh_count > super::chunks::MAX_ITEMS {
        builder.truncate();
    }
}
