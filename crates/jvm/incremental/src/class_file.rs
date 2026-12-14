use std::str;

use bumpalo::{
    Bump,
    collections::{String as ArenaString, Vec as ArenaVec},
};

use super::config::{
    CLASS, CONTINUATION_BITS, CONTINUATION_MASK, DOUBLE, DYNAMIC, FIELD_REF, FLOAT, INTEGER, INTERFACE_METHOD_REF,
    INVOKE_DYNAMIC, LONG, METHOD_HANDLE, METHOD_REF, METHOD_TYPE, MODULE, NAME_AND_TYPE, PACKAGE, STRING,
    THREE_BYTE_MASK, TWO_BYTE_MASK, UTF8,
};

#[derive(Clone, Copy)]
pub(crate) struct Cursor<'b> {
    bytes: &'b [u8],
    at: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Pool<'b> {
    bytes: &'b [u8],
    offsets: &'b [usize],
    arena: &'b Bump,
}

impl<'b> Cursor<'b> {
    pub(crate) const fn new(bytes: &'b [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub(crate) fn take(&mut self, len: usize) -> Option<&'b [u8]> {
        let taken = self.bytes.get(self.at..self.at.checked_add(len)?)?;
        self.at += len;
        Some(taken)
    }

    pub(crate) fn skip(&mut self, len: usize) -> Option<()> {
        self.take(len).map(drop)
    }

    pub(crate) fn u1(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    pub(crate) fn u2(&mut self) -> Option<u16> {
        self.take(2)?.first_chunk().copied().map(u16::from_be_bytes)
    }

    pub(crate) fn u4(&mut self) -> Option<u32> {
        self.take(4)?.first_chunk().copied().map(u32::from_be_bytes)
    }

    pub(crate) fn index(&mut self) -> Option<usize> {
        self.u2().map(usize::from)
    }

    pub(crate) fn split(&mut self) -> Option<Self> {
        let len = usize::try_from(self.u4()?).ok()?;
        self.take(len).map(Self::new)
    }
}

impl<'b> Pool<'b> {
    pub(crate) fn read(cursor: &mut Cursor<'b>, arena: &'b Bump) -> Option<Self> {
        let count = cursor.index()?;
        let mut offsets = ArenaVec::with_capacity_in(count, arena);
        offsets.push(0);
        while offsets.len() < count {
            offsets.push(cursor.at);
            let size = match cursor.u1()? {
                UTF8 => cursor.index()?,
                CLASS | STRING | METHOD_TYPE | MODULE | PACKAGE => 2,
                METHOD_HANDLE => 3,
                INTEGER | FLOAT | FIELD_REF | METHOD_REF | INTERFACE_METHOD_REF | NAME_AND_TYPE | DYNAMIC
                | INVOKE_DYNAMIC => 4,
                LONG | DOUBLE => {
                    offsets.push(0);
                    8
                }
                _ => return None,
            };
            cursor.skip(size)?;
        }
        Some(Self {
            bytes: cursor.bytes,
            offsets: offsets.into_bump_slice(),
            arena,
        })
    }

    pub(crate) fn tags(self) -> impl Iterator<Item = (usize, u8)> {
        self.offsets
            .iter()
            .enumerate()
            .filter(|&(_, &at)| at > 0)
            .filter_map(move |(index, &at)| Some((index, *self.bytes.get(at)?)))
    }

    pub(crate) fn entry(self, index: usize, tag: u8) -> Option<Cursor<'b>> {
        let mut cursor = Cursor {
            bytes: self.bytes,
            at: *self.offsets.get(index).filter(|&&at| at > 0)?,
        };
        (cursor.u1()? == tag).then_some(cursor)
    }

    pub(crate) fn utf8(self, index: usize) -> Option<&'b str> {
        let text = self.text(index)?;
        str::from_utf8(text).ok().or_else(|| modified(text, self.arena))
    }

    pub(crate) fn named(self, index: usize, tag: u8) -> Option<&'b str> {
        self.utf8(self.entry(index, tag)?.index()?)
    }

    pub(crate) fn constant(self, index: usize) -> Option<(u8, &'b [u8])> {
        let tag = *self.bytes.get(*self.offsets.get(index)?)?;
        let mut entry = self.entry(index, tag)?;
        let value = match tag {
            INTEGER | FLOAT => entry.take(4)?,
            LONG | DOUBLE => entry.take(8)?,
            STRING => self.text(entry.index()?)?,
            _ => return None,
        };
        Some((tag, value))
    }

    fn text(self, index: usize) -> Option<&'b [u8]> {
        let mut entry = self.entry(index, UTF8)?;
        let len = entry.index()?;
        entry.take(len)
    }
}

fn modified<'b>(text: &[u8], arena: &'b Bump) -> Option<&'b str> {
    let mut units = ArenaVec::with_capacity_in(text.len(), arena);
    let mut bytes = text.iter().copied();
    while let Some(first) = bytes.next() {
        let mut next = || bytes.next().map(|byte| u16::from(byte & CONTINUATION_MASK));
        units.push(match first.leading_ones() {
            0 => u16::from(first),
            2 => (u16::from(first & TWO_BYTE_MASK) << CONTINUATION_BITS) | next()?,
            3 => {
                let high = u16::from(first & THREE_BYTE_MASK) << (2 * CONTINUATION_BITS);
                high | (next()? << CONTINUATION_BITS) | next()?
            }
            _ => return None,
        });
    }
    char::decode_utf16(units.iter().copied())
        .try_fold(ArenaString::new_in(arena), |mut decoded, character| {
            decoded.push(character.ok()?);
            Some(decoded)
        })
        .map(ArenaString::into_bump_str)
}
