use crate::document::rdr;

pub(crate) struct Cursor<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
    pub(crate) end: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(bytes: &'a [u8], pos: usize, end: usize) -> Self {
        Self { bytes, pos, end }
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        let value = rdr::u32_at(self.bytes, self.pos)?;
        self.pos += 4;
        (self.pos <= self.end).then_some(value)
    }

    pub(crate) fn i32(&mut self) -> Option<i32> {
        self.u32().map(|value| value as i32)
    }

    pub(crate) fn f32s(&mut self, count: usize) -> Option<()> {
        self.pos = self.pos.checked_add(count * 4)?;
        (self.pos <= self.end).then_some(())
    }

    pub(crate) fn skip(&mut self, count: usize) -> Option<()> {
        self.pos = self.pos.checked_add(count)?;
        (self.pos <= self.end).then_some(())
    }

    pub(crate) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(count)?;
        let slice = self.bytes.get(self.pos..end)?;
        (end <= self.end).then_some(slice)?;
        self.pos = end;
        Some(slice)
    }

    pub(crate) fn align16(&mut self) -> Option<()> {
        self.pos = if self.pos.is_multiple_of(16) {
            self.pos
        } else {
            (self.pos - self.pos % 16) + 16
        };
        (self.pos <= self.end).then_some(())
    }
}

pub(crate) fn align16(pos: usize) -> usize {
    if pos.is_multiple_of(16) {
        pos
    } else {
        (pos - pos % 16) + 16
    }
}
