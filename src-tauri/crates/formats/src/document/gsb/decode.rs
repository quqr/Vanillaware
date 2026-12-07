use super::super::rdr;
use super::{band, band_label, kind_plan, name, slots, Slot, HEADER};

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

pub(crate) fn crc32(data: &[u8]) -> u32 {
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
