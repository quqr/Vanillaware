//! GSB: GrimGrimoire's compiled drama/RTS script.
//!
//! Layout, all little endian:
//!
//! ```text
//! +0x00 u32  version word; low byte is the format version (0x19..0xdc seen)
//! +0x04 u32  zero
//! +0x08 u32  CRC-32 of the code stream, i.e. of `bytes[0x20..]`
//! +0x0c u32  zero
//! +0x10 ..   zero
//! +0x20 ..   code: `[u32 opcode][args]` repeated, strings inline
//! ```
//!
//! The interpreter is `FUN_7100012e34`, a single switch over the opcode that
//! advances a cursor by whole words and hands string arguments to
//! `FUN_71000162f8` (`cursor += (strlen + 4) & ~3`). Every argument list below
//! is read off that switch or off the helper it calls; the three variable-length
//! ops (`0x8035`, `0x8043`, `0x807d`) take a leading kind word and dispatch on it
//! exactly like the interpreter does.

use std::path::Path;

use super::arena::{Builder, DocArena, DocMark};
use super::rdr;
use super::resolve::Resolver;
use crate::primitives::{FileGraphDto, GraphEdgeDto, GraphNodeDto};

const HEADER: usize = 0x20;
const MAX_LIST: usize = 500;

/// What one argument slot holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Int,
    Str,
    Byte,
}

/// Argument list of a fixed-shape opcode.
fn slots(op: u32) -> Option<&'static [Slot]> {
    use Slot::{Int as I, Str as S};
    const NONE: &[Slot] = &[];
    const ONE: &[Slot] = &[I];
    const TWO: &[Slot] = &[I, I];
    const THREE: &[Slot] = &[I, I, I];
    const FOUR: &[Slot] = &[I, I, I, I];
    const FIVE: &[Slot] = &[I, I, I, I, I];
    const SIX: &[Slot] = &[I, I, I, I, I, I];
    const NINE: &[Slot] = &[I, I, I, I, I, I, I, I, I];
    const TEXT: &[Slot] = &[S, I, I, S, I, I];
    const STR: &[Slot] = &[S];
    const STR_INT: &[Slot] = &[S, I];
    const STR_TWO: &[Slot] = &[S, I, I];
    const STR_SIX: &[Slot] = &[S, I, I, I, I, I, I];
    const TWO_STR: &[Slot] = &[S, S];
    const STR_STR: &[Slot] = &[S, I, S, S];
    const STR_STR_INT: &[Slot] = &[S, S, I];
    const STR_THREE: &[Slot] = &[S, I, I, I];
    const INT_BYTES: &[Slot] = &[I, Slot::Byte, Slot::Byte, Slot::Byte, Slot::Byte];

    Some(match op {
        0x8000 | 0x8001 | 0x8004 | 0x8005 | 0x8012 | 0x8017 | 0x801c | 0x801d | 0x801e | 0x8021
        | 0x8025 | 0x8026 | 0x8027 | 0x802e | 0x802f | 0x803a | 0x803b | 0x803d | 0x8046
        | 0x805d | 0x8060 | 0x8061 | 0x8062 | 0x806d | 0x8075 | 0x807b | 0x8082 | 0x8087
        | 0x8088 | 0x8089 | 0x808c | 0xffff_ffff => NONE,
        0x8002 | 0x8003 | 0x8006 | 0x800d | 0x800e | 0x800f | 0x8010 | 0x8011 | 0x8014 | 0x8028
        | 0x8029 | 0x802a | 0x8030 | 0x8031 | 0x8032 | 0x803c | 0x8041 | 0x8042 | 0x805e
        | 0x8063 | 0x8068 | 0x8069 | 0x806b | 0x806c | 0x8070 | 0x8074 | 0x8079 | 0x807c
        | 0x8081 | 0x8085 => ONE,
        0x8015 | 0x8018 | 0x8019 | 0x801a | 0x801b | 0x802b | 0x802c | 0x802d | 0x8034 | 0x8039
        | 0x803e | 0x803f | 0x8040 | 0x8044 | 0x8057 | 0x8058 | 0x805a | 0x805c | 0x8067
        | 0x8072 | 0x8073 | 0x8076 | 0x8077 | 0x8078 | 0x807a | 0x8083 | 0x8084 | 0x8086
        | 0x808b => TWO,
        0x8007 | 0x8008 | 0x8009 | 0x800a | 0x800b | 0x800c | 0x8035 | 0x8043 | 0x807d => {
            return None
        }
        0x8016 | 0x8022 | 0x8023 | 0x8024 | 0x805b | 0x806e => STR,
        0x8036 | 0x8037 | 0x8038 => TEXT,
        0x8047 | 0x804a => TWO_STR,
        0x8013 | 0x8048 | 0x8059 | 0x805f | 0x8064 | 0x8045 => STR_INT,
        0x8049 | 0x8066 => THREE,
        0x804b => NINE,
        0x804c => TWO,
        0x801f => SIX,
        0x8020 => FOUR,
        0x804d => STR_STR,
        0x804e | 0x804f => STR_TWO,
        0x8050 | 0x8051 => STR_SIX,
        0x8053 => FOUR,
        0x8054 | 0x8033 => FIVE,
        0x8055 | 0x8056 => INT_BYTES,
        0x8065 => STR_STR_INT,
        0x806a => STR_THREE,
        0x806f | 0x8071 | 0x807e | 0x807f | 0x8080 => THREE,
        0x808a => FOUR,
        _ => return None,
    })
}

/// How a variable-length opcode dispatches on its leading kind word.
fn kind_plan(op: u32, kind: u32) -> &'static [Slot] {
    use Slot::Int as I;
    const NONE: &[Slot] = &[];
    const TWO: &[Slot] = &[I, I];
    const FOUR: &[Slot] = &[I, I, I, I];
    const STR_ONE: &[Slot] = &[Slot::Str, I];
    match op {
        // `FUN_7100014fb4`: clock/calendar setters; kinds 4 and 5 read h and m.
        0x8035 => match kind {
            4 | 5 => TWO,
            _ => NONE,
        },
        // `FUN_71000153ac`: entity and camera commands.
        0x8043 => match kind {
            2 | 9 | 10 | 11 => TWO,
            3 => STR_ONE,
            5 => FOUR,
            _ => NONE,
        },
        // `FUN_7100015b54`: object descriptor; kind 1 carries a table of
        // (name, id) pairs, so it is decoded separately.
        0x807d => match kind {
            0 => &[I, Slot::Str],
            3 => &[I, I, Slot::Str, I, I, I, I, I, I, I, I],
            4 => &[I, I, I, I, I, I, I, I, I],
            5 => &[I, Slot::Str, I],
            6 => &[I, I, I, I, I, I, I, I, I, I, I],
            _ => NONE,
        },
        _ => NONE,
    }
}

fn name(op: u32) -> &'static str {
    match op {
        0x8002 => "jmp",
        0x8003 => "jcc",
        0x8006 => "cmp",
        0x8007 => "pred.eqf",
        0x8008 => "pred.eq",
        0x8009 => "pred.lt",
        0x800a => "pred.le",
        0x800b => "pred.gt",
        0x800c => "pred.ge",
        0x8013 => "call",
        0x801f => "select",
        0x8027 => "ret",
        0x802b => "calli",
        0xffff_ffff => "halt",
        _ => "",
    }
}

/// Mnemonic of an opcode, empty when the interpreter gives it no name.
pub fn mnemonic(op: u32) -> &'static str {
    name(op)
}

/// The role a string plays, judged only by its extension. `None` means the
/// string is not a file name at all - an actor alias, a label, a message key.
pub fn asset_role(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    let dot = lower.rfind('.')?;
    Some(match &lower[dot + 1..] {
        "gsb" => "script",
        "txt" => "text",
        "mbs" | "mbp" => "model",
        "ftx" | "ftp" => "texture",
        "fsb" => "animation",
        "otm" => "object",
        "mpd" => "background",
        "vs2" => "voice",
        _ => return None,
    })
}

/// The CRC stored in the header and the one the payload actually hashes to.
pub fn crc_status(bytes: &[u8]) -> (u32, u32) {
    let stored = rdr::u32_at(bytes, 8).unwrap_or(0);
    let computed = bytes.get(HEADER..).map(crc32).unwrap_or(0);
    (stored, computed)
}

/// Control-flow ops, taken from the interpreter's own switch: the three that
/// redirect the cursor (`0x8002` absolute, `0x8003` conditional, `0x802b` via a
/// table), the `0x8006` comparison that feeds `0x8003`, the `0x8013` script
/// call, and the two terminators.
pub fn is_control(op: u32) -> bool {
    matches!(
        op,
        0x8002 | 0x8003 | 0x8006 | 0x8007..=0x800c | 0x8013 | 0x8027 | 0x802b | 0xffff_ffff
    )
}

/// Map band of one instruction: control flow, an instruction that carries a
/// string, or a purely numeric instruction. Deliberately observable - it says
/// nothing about what the handler does beyond whether it needs a name.
pub fn band(op: u32, has_string: bool) -> usize {
    if is_control(op) {
        0
    } else if has_string {
        1
    } else {
        2
    }
}

pub fn band_label(slot: usize) -> &'static str {
    match slot {
        0 => "control",
        1 => "name",
        _ => "data",
    }
}

#[derive(Default)]
pub struct Instr {
    pub at: usize,
    pub op: u32,
    pub args: Vec<String>,
    pub strings: Vec<String>,
}

impl Instr {
    pub fn label(&self) -> String {
        match name(self.op) {
            "" => format!("op_{:04x}", self.op),
            value => format!("{value} {:#06x}", self.op),
        }
    }

    pub fn band(&self) -> usize {
        band(self.op, !self.strings.is_empty())
    }

    pub fn band_label(&self) -> &'static str {
        band_label(self.band())
    }
}

fn align(text_len: usize) -> usize {
    (text_len + 4) & !3
}

fn read_str(bytes: &[u8], at: usize) -> Option<(String, usize)> {
    let rest = bytes.get(at..)?;
    let end = rest.iter().position(|&byte| byte == 0)?;
    let text = String::from_utf8_lossy(&rest[..end]).into_owned();
    Some((text, at + align(end)))
}

pub fn decode(bytes: &[u8], at: usize) -> Option<Instr> {
    let op = rdr::u32_at(bytes, at)?;
    let mut cursor = at + 4;
    let mut out = Instr {
        at,
        op,
        ..Instr::default()
    };

    let push_byte = |cursor: &mut usize, out: &mut Instr| -> Option<()> {
        let value = *bytes.get(*cursor)?;
        out.args.push(value.to_string());
        *cursor += 1;
        Some(())
    };

    let push_int = |cursor: &mut usize, out: &mut Instr| -> Option<()> {
        let value = rdr::u32_at(bytes, *cursor)?;
        let float = rdr::f32_at(bytes, *cursor)?;
        out.args.push(if value > 0x7fff_ffff {
            format!("{}", value as i32)
        } else if float.is_finite()
            && float.abs() > 1e-4
            && float.abs() < 1e7
            && (float.fract()).abs() > 1e-4
        {
            format!("{value} ({float:.4})")
        } else {
            format!("{value}")
        });
        *cursor += 4;
        Some(())
    };

    if op == 0x807d {
        let kind = rdr::u32_at(bytes, cursor)?;
        cursor += 4;
        out.args.push(format!("kind {kind}"));
        if kind == 1 {
            let a = rdr::u32_at(bytes, cursor)?;
            let b = rdr::u32_at(bytes, cursor + 4)?;
            let count = rdr::u32_at(bytes, cursor + 8)?;
            cursor += 12;
            out.args.push(format!("{a} {b} n={count}"));
            for _ in 0..count {
                let (text, next) = read_str(bytes, cursor)?;
                cursor = next;
                let id = rdr::u32_at(bytes, cursor)?;
                cursor += 4;
                out.args.push(format!("{text} #{id}"));
                out.strings.push(text);
            }
        } else {
            for slot in kind_plan(op, kind) {
                match slot {
                    Slot::Int => push_int(&mut cursor, &mut out)?,
                    Slot::Byte => push_byte(&mut cursor, &mut out)?,
                    Slot::Str => {
                        let (text, next) = read_str(bytes, cursor)?;
                        cursor = next;
                        out.args.push(format!("\"{text}\""));
                        out.strings.push(text);
                    }
                }
            }
        }
        return Some(Instr {
            args: out.args,
            strings: out.strings,
            ..out
        });
    }

    if let Some(list) = slots(op) {
        for slot in list {
            match slot {
                Slot::Int => push_int(&mut cursor, &mut out)?,
                Slot::Byte => push_byte(&mut cursor, &mut out)?,
                Slot::Str => {
                    let (text, next) = read_str(bytes, cursor)?;
                    cursor = next;
                    out.args.push(format!("\"{text}\""));
                    out.strings.push(text);
                }
            }
        }
    } else if op == 0x8035 || op == 0x8043 {
        let kind = rdr::u32_at(bytes, cursor)?;
        cursor += 4;
        out.args.push(format!("kind {kind}"));
        for slot in kind_plan(op, kind) {
            match slot {
                Slot::Int => push_int(&mut cursor, &mut out)?,
                Slot::Byte => push_byte(&mut cursor, &mut out)?,
                Slot::Str => {
                    let (text, next) = read_str(bytes, cursor)?;
                    cursor = next;
                    out.args.push(format!("\"{text}\""));
                    out.strings.push(text);
                }
            }
        }
    } else {
        return None;
    }

    if cursor > bytes.len() {
        return None;
    }
    Some(Instr {
        args: out.args,
        strings: out.strings,
        ..out
    })
}

/// Decoded program: every instruction plus the strings it carried.
pub struct Program {
    pub instructions: Vec<Instr>,
    pub strings: Vec<String>,
    pub error: Option<String>,
}

impl Program {
    pub fn ops(&self) -> impl Iterator<Item = (usize, u32, usize)> + '_ {
        self.instructions
            .iter()
            .map(|instr| (instr.at, instr.op, instr.args.len()))
    }

    pub fn band(&self, index: usize) -> usize {
        self.instructions.get(index).map(Instr::band).unwrap_or(2)
    }

    pub fn args(&self, index: usize) -> Option<&[String]> {
        self.instructions.get(index).map(|i| i.args.as_slice())
    }

    pub fn len(&self) -> usize {
        self.instructions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instructions.is_empty()
    }
}

/// Walk the code stream. Returns whatever decoded before a problem, plus the
/// reason it stopped, so the viewer can still show a partial listing.
pub fn decode_stream(bytes: &[u8]) -> Program {
    let mut instructions = Vec::new();
    let mut strings = Vec::new();
    let mut cursor = HEADER;
    let mut error = None;
    while cursor < bytes.len() {
        if bytes.len() - cursor < 4 {
            error = Some(format!(
                "{} stray bytes at {cursor:#x}",
                bytes.len() - cursor
            ));
            break;
        }
        match decode(bytes, cursor) {
            Some(instr) => {
                strings.extend(instr.strings.iter().cloned());
                instructions.push(instr);
                match width(bytes, cursor) {
                    Some(len) => cursor += len,
                    None => {
                        error = Some(format!("cannot measure {:#x}", cursor));
                        break;
                    }
                }
            }
            None => {
                let op = rdr::u32_at(bytes, cursor).unwrap_or(0);
                error = Some(format!("unknown opcode {op:#x} at {cursor:#x}"));
                break;
            }
        }
    }
    Program {
        instructions,
        strings,
        error,
    }
}

/// Byte width of the instruction starting at `at`, including its opcode word.
pub fn width(bytes: &[u8], at: usize) -> Option<usize> {
    if at > bytes.len() {
        return None;
    }
    let mut cursor = at;
    let op = rdr::u32_at(bytes, cursor)?;
    cursor += 4;
    let take = |cursor: &mut usize, slot: Slot| -> Option<()> {
        match slot {
            Slot::Int => {
                rdr::u32_at(bytes, *cursor)?;
                *cursor += 4;
            }
            Slot::Str => {
                let (_, next) = read_str(bytes, *cursor)?;
                *cursor = next;
            }
            Slot::Byte => {
                bytes.get(*cursor)?;
                *cursor += 1;
            }
        }
        Some(())
    };
    if op == 0x807d {
        let kind = rdr::u32_at(bytes, cursor)?;
        cursor += 4;
        if kind == 1 {
            let count = rdr::u32_at(bytes, cursor + 8)?;
            cursor += 12;
            for _ in 0..count {
                let (_, next) = read_str(bytes, cursor)?;
                cursor = next + 4;
            }
        } else {
            for slot in kind_plan(op, kind) {
                take(&mut cursor, *slot)?;
            }
        }
    } else if let Some(list) = slots(op) {
        for slot in list {
            take(&mut cursor, *slot)?;
        }
    } else if op == 0x8035 || op == 0x8043 {
        let kind = rdr::u32_at(bytes, cursor)?;
        cursor += 4;
        for slot in kind_plan(op, kind) {
            take(&mut cursor, *slot)?;
        }
    } else {
        return None;
    }
    Some(cursor - at)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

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
