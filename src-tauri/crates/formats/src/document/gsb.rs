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

use super::rdr;

pub(crate) const HEADER: usize = 0x20;
pub(crate) const MAX_LIST: usize = 500;

/// What one argument slot holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    Int,
    Str,
    Byte,
}

/// Argument list of a fixed-shape opcode.
pub(crate) fn slots(op: u32) -> Option<&'static [Slot]> {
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
pub(crate) fn kind_plan(op: u32, kind: u32) -> &'static [Slot] {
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

pub(crate) fn name(op: u32) -> &'static str {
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

mod decode;
mod doc;

use decode::crc32;
pub use decode::{decode, decode_stream, width, Instr, Program};
pub use doc::{build, graph};
