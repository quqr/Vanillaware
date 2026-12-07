use super::super::rdr;
use super::RECORD_END;

#[derive(Debug, Clone)]
pub enum Value {
    Int(i32),
    Float(f32),
    Bool(bool),
    Rgba([u8; 4]),
    Raw4(u32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Mat4(Vec<f32>),
    Text(String),
}

#[derive(Debug, Clone)]
pub enum Node {
    Value(Value),
    End,
    Array {
        count: u32,
        grouped: bool,
        items: Vec<Node>,
    },
    Record(Vec<Node>),
}

#[derive(Debug, Clone)]
pub struct Plate {
    pub at: usize,
    pub id: i32,
    pub position: [f32; 3],
    pub corners: Vec<i32>,
}

#[derive(Debug, Clone)]
pub struct Quad {
    pub at: usize,
    pub corners: [[f32; 3]; 4],
    pub name: String,
}

pub struct Bst {
    pub names: Vec<String>,
    pub records: Vec<Node>,
    pub plates: Vec<Plate>,
    pub quads: Vec<Quad>,
    pub end: usize,
    pub unknown_tag: Option<(usize, u8)>,
}

pub(crate) struct Parser<'a> {
    pub(crate) bytes: &'a [u8],
}

impl<'a> Parser<'a> {
    pub(crate) fn skip_values(&self, at: usize, count: u32) -> Option<usize> {
        let mut cursor = at;
        for _ in 0..count {
            cursor = self.value_end(cursor)?;
        }
        Some(cursor)
    }

    pub(crate) fn skip_groups(&self, at: usize, count: u32) -> Option<usize> {
        let mut cursor = at;
        for _ in 0..count {
            let mut guard = 0usize;
            while *self.bytes.get(cursor)? != RECORD_END {
                cursor = self.value_end(cursor)?;
                guard += 1;
                if guard > 8192 {
                    return None;
                }
            }
            cursor += 1;
        }
        Some(cursor)
    }

    pub(crate) fn value_end(&self, at: usize) -> Option<usize> {
        let tag = *self.bytes.get(at)?;
        let fixed = match tag {
            0x05 | 0x06 | 0x09 | 0x14 | 0x15 => 4usize,
            0x0b => 1,
            0x08 | 0x1f => 8,
            0x20 => 12,
            0x23 => 64,
            0x28 => {
                let len = rdr::u32_at(self.bytes, at + 1)? as usize;
                let end = at.checked_add(6 + len)?;
                return (end <= self.bytes.len()).then_some(end);
            }
            0x33 => {
                let count = rdr::u32_at(self.bytes, at + 1)?;
                return self.skip_values(at + 5, count);
            }
            RECORD_END => return Some(at + 1),
            _ => return None,
        };
        let end = at + 1 + fixed;
        (end <= self.bytes.len()).then_some(end)
    }

    pub(crate) fn array_span(&self, at: usize, allow_group: bool) -> Option<(usize, bool)> {
        let count = rdr::u32_at(self.bytes, at + 1)?;
        let scalar = self.skip_values(at + 5, count)?;
        if self.lands(scalar) || !allow_group {
            return Some((scalar, false));
        }
        if let Some(grouped) = self.skip_groups(at + 5, count) {
            if self.lands(grouped) {
                return Some((grouped, true));
            }
        }
        Some((scalar, false))
    }

    pub(crate) fn lands(&self, at: usize) -> bool {
        at == self.bytes.len() || self.bytes.get(at) == Some(&RECORD_END)
    }

    pub(crate) fn node(&self, at: usize, allow_group: bool) -> Option<(Node, usize)> {
        let tag = *self.bytes.get(at)?;
        if tag == RECORD_END {
            return Some((Node::End, at + 1));
        }
        if tag == 0x33 {
            let count = rdr::u32_at(self.bytes, at + 1)?;
            let (end, grouped) = self.array_span(at, allow_group)?;
            let mut items = Vec::new();
            let mut cursor = at + 5;
            for _ in 0..count {
                let (node, next) = if grouped {
                    self.record(cursor)?
                } else {
                    self.node(cursor, false)?
                };
                items.push(node);
                cursor = next;
                if cursor > end {
                    return None;
                }
            }
            return Some((
                Node::Array {
                    count,
                    grouped,
                    items,
                },
                end,
            ));
        }
        let (value, end) = self.value(at)?;
        Some((Node::Value(value), end))
    }

    pub(crate) fn record(&self, at: usize) -> Option<(Node, usize)> {
        let mut items = Vec::new();
        let mut cursor = at;
        loop {
            if *self.bytes.get(cursor)? == RECORD_END {
                cursor += 1;
                break;
            }
            let allow_group = items.len() == 1;
            let (node, next) = self.node(cursor, allow_group)?;
            if next <= cursor {
                return None;
            }
            items.push(node);
            cursor = next;
        }
        Some((Node::Record(items), cursor))
    }

    pub(crate) fn value(&self, at: usize) -> Option<(Value, usize)> {
        let tag = *self.bytes.get(at)?;
        let end = self.value_end(at)?;
        let value = match tag {
            0x05 | 0x06 => Value::Int(rdr::i32_at(self.bytes, at + 1)?),
            0x09 => Value::Float(rdr::f32_at(self.bytes, at + 1)?),
            0x0b => Value::Bool(*self.bytes.get(at + 1)? != 0),
            0x14 => Value::Rgba([
                *self.bytes.get(at + 1)?,
                *self.bytes.get(at + 2)?,
                *self.bytes.get(at + 3)?,
                *self.bytes.get(at + 4)?,
            ]),
            0x15 => Value::Raw4(rdr::u32_at(self.bytes, at + 1)?),
            0x08 => Value::Vec2([
                rdr::f32_at(self.bytes, at + 1)?,
                rdr::f32_at(self.bytes, at + 5)?,
            ]),
            0x1f => Value::Vec2([
                rdr::f32_at(self.bytes, at + 1)?,
                rdr::f32_at(self.bytes, at + 5)?,
            ]),
            0x20 => Value::Vec3([
                rdr::f32_at(self.bytes, at + 1)?,
                rdr::f32_at(self.bytes, at + 5)?,
                rdr::f32_at(self.bytes, at + 9)?,
            ]),
            0x23 => {
                let mut matrix = Vec::with_capacity(16);
                for index in 0..16 {
                    matrix.push(rdr::f32_at(self.bytes, at + 1 + index * 4)?);
                }
                Value::Mat4(matrix)
            }
            0x28 => {
                let len = rdr::u32_at(self.bytes, at + 1)? as usize;
                let raw = self.bytes.get(at + 5..at + 5 + len)?;
                Value::Text(String::from_utf8_lossy(raw).to_string())
            }
            _ => return None,
        };
        Some((value, end))
    }
}
