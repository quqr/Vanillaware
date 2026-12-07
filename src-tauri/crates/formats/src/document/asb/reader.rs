use std::sync::Arc;

use super::model::{DataType, FuncInfo, TemplateSub, TypeInfo, TT_IDENTIFIER};
use super::ops::dtype_brief;
use crate::document::asb_ops::ASB_OPS;

pub struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
    strings: Vec<String>,
    dtypes: Vec<Arc<DataType>>,
    pub(crate) strip_debug: bool,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            strings: Vec::new(),
            dtypes: Vec::new(),
            strip_debug: false,
        }
    }

    pub(crate) fn read(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(count).ok_or("offset overflow")?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| format!("read {count} at {:#x}/{:#x}", self.pos, self.bytes.len()))?;
        self.pos = end;
        Ok(slice)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, String> {
        Ok(self.read(1)?[0])
    }

    pub(crate) fn u32(&mut self) -> Result<u32, String> {
        let raw = self.read(4)?;
        Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn be(&mut self, count: usize) -> Result<u64, String> {
        let raw = self.read(count)?;
        Ok(raw.iter().fold(0u64, |acc, &byte| (acc << 8) | byte as u64))
    }

    pub fn enc_int(&mut self) -> Result<i64, String> {
        let mut byte = self.u8()?;
        let negative = byte & 0x80 != 0;
        byte &= 0x7f;
        let value = if byte == 0x7f {
            self.be(8)? as i64
        } else if byte & 0x7e == 0x7e {
            ((byte as u64 & 0x01) << 48 | self.be(6)?) as i64
        } else if byte & 0x7c == 0x7c {
            ((byte as u64 & 0x03) << 40 | self.be(5)?) as i64
        } else if byte & 0x78 == 0x78 {
            ((byte as u64 & 0x07) << 32 | self.be(4)?) as i64
        } else if byte & 0x70 == 0x70 {
            ((byte as u64 & 0x0f) << 24 | self.be(3)?) as i64
        } else if byte & 0x60 == 0x60 {
            ((byte as u64 & 0x1f) << 16 | self.be(2)?) as i64
        } else if byte & 0x40 == 0x40 {
            ((byte as u64 & 0x1f) << 8 | self.be(1)?) as i64
        } else {
            (byte & 0x3f) as i64
        };
        Ok(if negative { -value } else { value })
    }

    /// Read a count and reject anything larger than the remaining byte count.
    /// Every table entry costs at least one byte, so that bound is enough to
    /// stop a forged count from reserving a huge buffer or spinning.
    pub fn take_count(&mut self, what: &str) -> Result<usize, String> {
        let value = self.enc_int()?;
        let count = value.max(0) as usize;
        let remaining = self.bytes.len().saturating_sub(self.pos);
        if count > remaining {
            return Err(format!(
                "{what} count {count} exceeds remaining {remaining} bytes at {:#x}",
                self.pos
            ));
        }
        Ok(count)
    }

    pub(crate) fn string(&mut self) -> Result<String, String> {
        let value = self.enc_int()?;
        if value & 1 != 0 {
            let index = (value >> 1) as usize;
            return Ok(self.strings.get(index).cloned().unwrap_or_default());
        }
        let len = (value >> 1) as usize;
        let text = if len == 0 {
            String::new()
        } else {
            String::from_utf8_lossy(self.read(len)?).into_owned()
        };
        self.strings.push(text.clone());
        Ok(text)
    }

    pub(crate) fn type_info(&mut self) -> Result<Option<TypeInfo>, String> {
        let tag = self.u8()?;
        match tag {
            0 => Ok(None),
            b'l' => {
                let sub = self.type_info()?;
                Ok(Some(TypeInfo::List(Box::new(sub))))
            }
            b'a' => {
                let name = self.string()?;
                let namespace = self.string()?;
                let count = self.enc_int()?;
                let mut subs = Vec::new();
                for _ in 0..count.max(0) {
                    let kind = self.u8()?;
                    match kind {
                        b's' => subs.push(TemplateSub::Sub(self.data_type()?)),
                        b't' => subs.push(TemplateSub::Tok(self.enc_int()?)),
                        other => return Err(format!("template sub tag {other:?}")),
                    }
                }
                Ok(Some(TypeInfo::Template {
                    name,
                    namespace,
                    subs,
                }))
            }
            b's' => Ok(Some(TypeInfo::Subtype(self.string()?))),
            b'o' => {
                let name = self.string()?;
                let namespace = self.string()?;
                Ok(Some(TypeInfo::Object { name, namespace }))
            }
            b'c' => {
                let name = self.string()?;
                let parent = self.type_info()?;
                Ok(Some(TypeInfo::Funcdef {
                    name,
                    parent: Box::new(parent),
                }))
            }
            other => Err(format!("type_info tag {other:?} at {:#x}", self.pos - 1)),
        }
    }

    pub(crate) fn data_type(&mut self) -> Result<Arc<DataType>, String> {
        let value = self.enc_int()?;
        if value != 0 {
            let index = (value - 1) as usize;
            return self
                .dtypes
                .get(index)
                .cloned()
                .ok_or_else(|| format!("dtype cache {index} out of range at {:#x}", self.pos));
        }
        let token = self.enc_int()?;
        let type_info = if token == TT_IDENTIFIER {
            self.type_info()?
        } else {
            None
        };
        let bits = self.u8()?;
        let dtype = Arc::new(DataType {
            token,
            type_info,
            bits,
        });
        self.dtypes.push(dtype.clone());
        Ok(dtype)
    }
}

impl Reader<'_> {
    pub(crate) fn func_signature(&mut self) -> Result<(FuncInfo, bool), String> {
        let name = self.string()?;
        if name == "$dlgte" {
            return Ok((
                FuncInfo {
                    name,
                    ..Default::default()
                },
                true,
            ));
        }
        let ret = self.data_type()?;
        let param_count = self.take_count("parameter")?;
        for _ in 0..param_count {
            self.data_type()?;
        }
        if param_count > 0 {
            let inout = self.take_count("in/out parameter")?;
            for _ in 0..inout {
                self.enc_int()?;
            }
        }
        let ftype = self.enc_int()?;
        if param_count > 0 {
            let defaults = self.take_count("default argument")?;
            for _ in 0..defaults {
                self.string()?;
            }
        }
        let obj = self.type_info()?;
        if obj.is_some() {
            self.u8()?;
        } else if ftype == 4 {
            let tag = self.u8()?;
            if tag == b'n' {
                self.string()?;
            } else {
                self.type_info()?;
            }
        } else {
            self.string()?;
        }
        Ok((
            FuncInfo {
                name,
                ret: dtype_brief(&ret),
                params: param_count,
                ftype,
                ..Default::default()
            },
            false,
        ))
    }

    pub(crate) fn byte_code(&mut self) -> Result<Vec<(u8, Vec<i64>)>, String> {
        let count = self.take_count("instruction")?;
        let mut out = Vec::with_capacity(count.min(4096));
        for index in 0..count {
            let at = self.pos;
            let op = self.u8()?;
            let kind = ASB_OPS
                .get(op as usize)
                .map(|(_, kind)| *kind)
                .ok_or_else(|| format!("unknown opcode {op} (instruction {index}) at {at:#x}"))?;
            let arg_count = match kind {
                crate::document::asb_ops::ArgKind::None => 0,
                crate::document::asb_ops::ArgKind::One => 1,
                crate::document::asb_ops::ArgKind::Two => 2,
                crate::document::asb_ops::ArgKind::Three => 3,
            };
            let mut args = Vec::with_capacity(arg_count);
            for _ in 0..arg_count {
                args.push(self.enc_int()?);
            }
            out.push((op, args));
        }
        Ok(out)
    }
}
