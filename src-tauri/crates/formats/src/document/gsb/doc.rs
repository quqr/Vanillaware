use std::path::Path;

use super::super::arena::{Builder, DocArena, DocMark};
use super::super::rdr;
use super::super::resolve::Resolver;
use super::decode::crc32;
use super::{asset_role, band, band_label, decode_stream, name, HEADER, MAX_LIST};
use crate::primitives::{FileGraphDto, GraphEdgeDto, GraphNodeDto};

pub fn build(bytes: &[u8]) -> DocArena {
    let mut builder = Builder::new();
    let root = builder.root("GSB");
    builder.field(root, "size", bytes.len().to_string());

    if bytes.len() < HEADER {
        builder.warn("file is shorter than the 0x20 byte header");
        builder.mark(root, DocMark::Error);
        return builder.finish();
    }

    let version = rdr::u32_at(bytes, 0).unwrap_or(0);
    let stamp = rdr::u32_at(bytes, 4).unwrap_or(0);
    let stored = rdr::u32_at(bytes, 8).unwrap_or(0);
    let reserved = rdr::u32_at(bytes, 0x0c).unwrap_or(0);
    let computed = crc32(&bytes[HEADER..]);

    let header = builder.group(root, Some("header"), "Header");
    builder.field(header, "version", format!("{version:#010x}"));
    builder.field(header, "versionByte", format!("{:#04x}", version & 0xff));
    builder.field(header, "stamp", format!("{stamp:#010x}"));
    builder.field(header, "crc", format!("{stored:#010x}"));
    builder.field(header, "reserved", format!("{reserved:#010x}"));

    builder.check(
        "gsb.crc",
        "the header CRC equals CRC-32 of the code stream",
        stored == computed,
        Some(format!("{stored:#010x} vs {computed:#010x}")),
    );
    builder.check(
        "gsb.reserved",
        "+0x04 and +0x0c are zero",
        stamp == 0 && reserved == 0,
        Some(format!("{stamp:#x} / {reserved:#x}")),
    );

    let program = decode_stream(bytes);
    let last = rdr::u32_at(bytes, bytes.len().saturating_sub(4)).unwrap_or(0);

    let summary = builder.group(root, Some("summary"), "Summary");
    builder.field(
        summary,
        "instructions",
        program.instructions.len().to_string(),
    );
    builder.field(summary, "strings", program.strings.len().to_string());
    builder.field(
        summary,
        "codeBytes",
        (bytes.len().saturating_sub(HEADER)).to_string(),
    );
    if let Some(error) = &program.error {
        builder.field(summary, "stopped", error.clone());
    }

    builder.check(
        "gsb.terminator",
        "the last word is the halt opcode",
        last == 0xffff_ffff,
        Some(format!("{last:#010x}")),
    );
    builder.check(
        "gsb.closed",
        "decoding reaches the end of the file exactly",
        program.error.is_none(),
        program.error.clone(),
    );

    let mut counts: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    for (_, op, _) in program.ops() {
        *counts.entry(op).or_insert(0) += 1;
    }
    let mut ordered: Vec<(u32, usize)> = counts.into_iter().collect();
    ordered.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let opcodes = builder.array(
        root,
        Some("opcodes"),
        format!("Opcodes ({})", ordered.len()),
    );
    for (op, count) in ordered.iter().take(MAX_LIST) {
        let group = builder.group(opcodes, Some(&format!("{op:#06x}")), format!("{op:#06x}"));
        builder.field(
            group,
            "name",
            match name(*op) {
                "" => format!("op_{op:04x}"),
                value => value.to_string(),
            },
        );
        builder.field(group, "band", band_label(band(*op, false)));
        builder.field(group, "count", count.to_string());
    }
    if ordered.len() > MAX_LIST {
        builder.truncate();
    }

    let list = builder.array(
        root,
        Some("code"),
        format!("Instructions ({})", program.instructions.len()),
    );
    for (index, instr) in program.instructions.iter().take(MAX_LIST).enumerate() {
        let label = match name(instr.op) {
            "" => format!("{:#06x}", instr.op),
            value => format!("{value} {:#06x}", instr.op),
        };
        let group = builder.group(list, Some(&index.to_string()), label);
        builder.field(group, "at", format!("{:#06x}", instr.at));
        builder.field(group, "opcode", format!("{:#06x}", instr.op));
        builder.field(group, "band", instr.band_label());
        if !instr.args.is_empty() {
            builder.field(group, "args", instr.args.join(", "));
        }
    }
    if program.instructions.len() > MAX_LIST {
        builder.truncate();
    }

    if !program.strings.is_empty() {
        let strings = builder.array(
            root,
            Some("strings"),
            format!("Strings ({})", program.strings.len()),
        );
        for (index, text) in program.strings.iter().take(MAX_LIST).enumerate() {
            let group = builder.group(strings, Some(&index.to_string()), format!("#{index}"));
            builder.field(group, "text", text.clone());
        }
        if program.strings.len() > MAX_LIST {
            builder.truncate();
        }
    }

    builder.finish()
}

/// Reference graph: every string in the script that looks like a file the
/// loader can resolve (`DRSC11B0.GSB`, `DRTX11B0.TXT`, `RTS_MSG.TXT`). The
/// engine's `0x8013` call opcode and `0x806e` scene opcode both name a file, so
/// these edges are the script's actual dependencies.
pub fn graph(bytes: &[u8], path: &Path) -> FileGraphDto {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut resolver = Resolver::new(base);
    let mut nodes = vec![GraphNodeDto {
        id: 0,
        label: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "GSB".into()),
        kind: "file".into(),
        detail: Some(format!("{} bytes", bytes.len())),
        path: Some(path.to_string_lossy().into_owned()),
        offset: None,
        status: None,
    }];
    let mut edges = Vec::new();
    let program = decode_stream(bytes);
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for text in &program.strings {
        let Some(role) = asset_role(text) else {
            continue;
        };
        if !seen.insert(text.clone()) {
            continue;
        }
        let (resolved, ok) = resolver.resolve(text);
        let id = nodes.len() as u32;
        nodes.push(GraphNodeDto {
            id,
            label: text.clone(),
            kind: "external".into(),
            detail: Some(role.into()),
            path: Some(resolved.to_string_lossy().into_owned()),
            offset: None,
            status: Some(if ok { "resolved" } else { "missing" }.into()),
        });
        edges.push(GraphEdgeDto {
            from: 0,
            to: id,
            label: role.into(),
        });
    }
    FileGraphDto {
        nodes,
        edges,
        truncated: program.error.is_some(),
    }
}
