use super::{
    Access, Cause, Cursor, RETENTION, RETENTION_POLICY, SOURCE_RETENTION, Visitor,
};

impl<'s> Visitor<'s> {
    pub(super) fn annotations(&mut self, access: Option<Access>, body: &mut Cursor<'s>) -> Option<()> {
        (0..body.index()?).try_for_each(|_| self.annotation(access, body))
    }

    pub(super) fn annotation(&mut self, access: Option<Access>, body: &mut Cursor<'s>) -> Option<()> {
        let descriptor = self.pool.utf8(body.index()?)?;
        if let Some(access) = access {
            self.descriptor(access, descriptor);
        }
        self.pairs(access, body)
    }

    pub(super) fn pairs(&mut self, access: Option<Access>, body: &mut Cursor<'s>) -> Option<()> {
        (0..body.index()?).try_for_each(|_| {
            body.skip(2)?;
            let tag = body.u1()?;
            self.value(access, tag, body)
        })
    }

    pub(super) fn value(&mut self, access: Option<Access>, tag: u8, body: &mut Cursor<'s>) -> Option<()> {
        match tag {
            b'e' => body.skip(4),
            b'c' => {
                let descriptor = self.pool.utf8(body.index()?)?;
                if let Some(access) = access {
                    self.descriptor(access, descriptor);
                }
                Some(())
            }
            b'@' => self.annotation(access, body),
            b'[' => (0..body.index()?).try_for_each(|_| {
                let tag = body.u1()?;
                self.value(access, tag, body)
            }),
            _ => body.skip(2),
        }
    }

    pub(super) fn type_annotations(&mut self, access: Access, body: &mut Cursor<'s>) -> Option<()> {
        (0..body.index()?).try_for_each(|_| {
            let target = match body.u1()? {
                0x00 | 0x01 | 0x16 => 1,
                0x10..=0x12 | 0x17 | 0x42..=0x46 => 2,
                0x13..=0x15 => 0,
                0x40 | 0x41 => body.index()? * 6,
                0x47..=0x4B => 3,
                _ => return None,
            };
            body.skip(target)?;
            let path = usize::from(body.u1()?);
            body.skip(path * 2)?;
            self.annotation(Some(access), body)
        })
    }

    pub(super) fn class_annotation(&mut self, body: &mut Cursor<'s>) -> Option<()> {
        let descriptor = self.pool.utf8(body.index()?)?;
        if !self.annotation || descriptor != RETENTION {
            self.descriptor(Access::Accessible, descriptor);
            return self.pairs(Some(Access::Accessible), body);
        }
        (0..body.index()?).try_for_each(|_| {
            let name = self.pool.utf8(body.index()?)?;
            let tag = body.u1()?;
            if tag != b'e' {
                return self.value(None, tag, body);
            }
            let kind = self.pool.utf8(body.index()?)?;
            let constant = self.pool.utf8(body.index()?)?;
            if kind == RETENTION_POLICY && constant == SOURCE_RETENTION {
                self.reason = Some(Cause::SourceRetention(name));
            }
            Some(())
        })
    }
}
