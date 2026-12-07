use crate::document::arena::Builder;
use crate::document::fmd::cursor::Cursor;
use crate::document::rdr;
use crate::document::text;

pub(crate) const MAX_ITEMS: u32 = 4096;

pub(crate) fn parse_jint(
    builder: &mut Builder,
    parent: u32,
    bytes: &[u8],
    start: usize,
    end: usize,
) {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(count) = cur.u32() else { return };
    let Some(root_index) = cur.i32() else { return };

    builder.field(parent, "nodeCount", count.to_string());
    builder.field(parent, "rootNode", root_index.to_string());

    let joints = builder.array(parent, Some("joints"), format!("Joints ({count})"));
    for index in 0..count.min(MAX_ITEMS) {
        let Some(n_a) = cur.u32() else { break };
        if n_a > 0x4000 || cur.skip(n_a as usize * 4).is_none() {
            builder.warn(format!("JINT node {index} has an invalid first field"));
            break;
        }
        let Some(name_len) = cur.u32() else { break };
        let Some(name_raw) = cur.take(name_len as usize) else {
            builder.warn(format!("JINT node {index} name out of range"));
            break;
        };
        let Some(parent_index) = cur.i32() else { break };
        let Some(_unk) = cur.i32() else { break };
        let Some(child_count) = cur.u32() else { break };
        if child_count > 0x4000 || cur.skip(child_count as usize * 4).is_none() {
            builder.warn(format!("JINT node {index} sub-table is invalid"));
            break;
        }
        if cur.skip(4 * 16 * 4).is_none() {
            builder.warn(format!("JINT node {index} matrix out of range"));
            break;
        }

        let key = format!("[{index}]");
        let name = text::utf8_or_sjis(name_raw);
        let node = builder.group(
            joints,
            Some(&key),
            if name.is_empty() {
                format!("joint[{index}]")
            } else {
                name
            },
        );
        builder.field(node, "parent", parent_index.to_string());
        builder.field(node, "children", child_count.to_string());
        builder.field(node, "nameLength", name_len.to_string());
    }
    if count > MAX_ITEMS {
        builder.truncate();
    }
}

pub(crate) fn parse_mtrl(
    builder: &mut Builder,
    parent: u32,
    bytes: &[u8],
    start: usize,
    end: usize,
) {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(count) = cur.u32() else { return };
    builder.field(parent, "count", count.to_string());

    let materials = builder.array(parent, Some("materials"), format!("Materials ({count})"));
    for index in 0..count.min(MAX_ITEMS) {
        let Some(name_len) = cur.u32() else { break };
        let Some(name_raw) = cur.take(name_len as usize) else {
            break;
        };
        let Some(tex_ref) = cur.i32() else { break };
        let Some(rgba) = cur.take(4) else { break };
        let Some(_a_flag) = cur.u32() else { break };
        let Some(int_count) = cur.u32() else { break };
        if int_count > 0x400 || cur.skip(int_count as usize * 4).is_none() {
            builder.warn(format!("MTRL[{index}] inline table out of range"));
            break;
        }
        let Some(skip_count) = cur.i32() else { break };
        if skip_count > 0 && cur.skip(skip_count as usize * 4).is_none() {
            builder.warn(format!("MTRL[{index}] skipped region out of range"));
            break;
        }

        let key = format!("[{index}]");
        let name = text::utf8_or_sjis(name_raw);
        let node = builder.group(
            materials,
            Some(&key),
            if name.is_empty() {
                format!("material[{index}]")
            } else {
                name
            },
        );
        builder.field(node, "texRef", tex_ref.to_string());
        builder.field(node, "rgba", rdr::hex(rgba));
    }
    if count > MAX_ITEMS {
        builder.truncate();
    }
}

pub(crate) fn parse_txtr(
    builder: &mut Builder,
    parent: u32,
    bytes: &[u8],
    start: usize,
    end: usize,
) {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(count) = cur.u32() else { return };
    builder.field(parent, "count", count.to_string());

    let textures = builder.array(parent, Some("textures"), format!("Textures ({count})"));
    for index in 0..count.min(MAX_ITEMS) {
        let Some(name_len) = cur.u32() else { break };
        let Some(raw) = cur.take(name_len as usize) else {
            break;
        };
        let key = format!("[{index}]");
        builder.text(
            textures,
            &key,
            format!("texture[{index}]"),
            text::utf8_or_sjis(raw),
            None,
        );
    }
    if count > MAX_ITEMS {
        builder.truncate();
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Material {
    pub(crate) page: i32,
    pub(crate) rgba: [u8; 4],
    pub(crate) tex_ref: i32,
}

pub(crate) const NO_MATERIAL: Material = Material {
    page: -1,
    rgba: [0xff; 4],
    tex_ref: -1,
};

pub(crate) fn material_table(bytes: &[u8]) -> Vec<Material> {
    let mut materials = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let size = rdr::u32_at(bytes, pos + 4).unwrap_or(0) as usize;
        if size < 8 || pos + size > bytes.len() {
            break;
        }
        if tag == b"MTRL" {
            collect_materials(bytes, pos + 8, pos + size, &mut materials);
        }
        pos += size;
    }
    materials
}

fn collect_materials(bytes: &[u8], start: usize, end: usize, out: &mut Vec<Material>) {
    let mut cur = Cursor::new(bytes, start, end);
    let Some(count) = cur.u32() else { return };
    for _ in 0..count.min(MAX_ITEMS) {
        let Some(name_len) = cur.u32() else { break };
        if cur.skip(name_len as usize).is_none() {
            break;
        }
        let Some(tex_ref) = cur.i32() else { break };
        let Some(rgba) = cur.take(4) else { break };
        let Some(_a_flag) = cur.u32() else { break };
        let Some(int_count) = cur.u32() else { break };
        if int_count > 0x400 || cur.skip(int_count as usize * 4).is_none() {
            break;
        }
        let Some(skip_count) = cur.i32() else { break };

        let mut material = Material {
            page: -1,
            rgba: [rgba[0], rgba[1], rgba[2], rgba[3]],
            tex_ref,
        };
        if skip_count > 0 {
            let Some(page) = rdr::u32_at(bytes, cur.pos) else {
                break;
            };
            material.page = page as i32;
            if cur.skip(skip_count as usize * 4).is_none() {
                break;
            }
        }
        out.push(material);
    }
}
