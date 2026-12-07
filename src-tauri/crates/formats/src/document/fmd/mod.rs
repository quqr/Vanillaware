mod chunks;
mod cursor;
mod mesh_doc;
mod mesh_scan;

pub use mesh_scan::mesh_scene;

use super::rdr;
use crate::document::arena::{Builder, DocArena, DocMark};
use crate::document::fmd::chunks::{parse_jint, parse_mtrl, parse_txtr};
use crate::document::fmd::mesh_doc::parse_mesh;

const HEAD_VERSION: u32 = 0x19;

pub fn build(bytes: &[u8]) -> DocArena {
    let mut builder = Builder::new();
    let root = builder.root("FMD");

    builder.field(root, "size", bytes.len().to_string());

    let chunks = builder.array(root, Some("chunks"), "Chunks");
    let mut pos = 0usize;
    let mut version_ok = true;

    while pos + 8 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        let size = rdr::u32_at(bytes, pos + 4).unwrap_or(0) as usize;
        if size < 8 || pos + size > bytes.len() {
            builder.warn(format!(
                "block {} has an invalid size={size}",
                rdr::ascii(tag)
            ));
            break;
        }

        let body_start = pos + 8;
        let end = pos + size;
        let tag_name = rdr::ascii(tag);
        let group = builder.group(
            chunks,
            Some(&format!("@{pos:x}")),
            format!("{tag_name} @{pos:#x}"),
        );
        builder.field(group, "tag", tag_name.clone());
        builder.field(group, "size", size.to_string());
        builder.bytes(group, Some("range"), "block range", pos as u64, size as u64);

        match tag {
            b"HEAD" => {
                let version = rdr::u32_at(bytes, body_start).unwrap_or(0);
                builder.field(group, "version", format!("0x{version:02x}"));
                version_ok = version == HEAD_VERSION;
                builder.check(
                    "fmd.version",
                    "HEAD version == 0x19",
                    version_ok,
                    Some(format!("0x{version:02x}")),
                );
            }
            b"JINT" => parse_jint(&mut builder, group, bytes, body_start, end),
            b"MTRL" => parse_mtrl(&mut builder, group, bytes, body_start, end),
            b"TXTR" => parse_txtr(&mut builder, group, bytes, body_start, end),
            b"MESH" => parse_mesh(&mut builder, group, bytes, body_start, end),
            b"ANIM" | b"POSE" => {
                let count = rdr::u32_at(bytes, body_start).unwrap_or(0);
                builder.field(group, "count", count.to_string());
            }
            _ => {
                builder.mark(group, DocMark::Note);
            }
        }

        pos = end;
    }

    builder.check(
        "fmd.closed",
        "block sequence closes exactly at EOF",
        pos == bytes.len(),
        Some(format!("{pos:#x} vs {:#x}", bytes.len())),
    );
    builder.check("fmd.versionGate", "version gate passes", version_ok, None);

    builder.finish()
}
