use super::{
    ANNOTATION_TAG, ARRAY_TAG, Access, CLASS_TAG, Cause, Cursor, ENUM_SIZE, ENUM_TAG, INDEX_SIZE, LOCAL_VARIABLE_SIZE,
    LOCAL_VARIABLE_TARGETS, PATH_ENTRY_SIZE, RETENTION, RETENTION_POLICY, SOURCE_RETENTION, TARGET_SIZES, Visitor,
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
            body.skip(INDEX_SIZE)?;
            let tag = body.u1()?;
            self.value(access, tag, body)
        })
    }

    pub(super) fn value(&mut self, access: Option<Access>, tag: u8, body: &mut Cursor<'s>) -> Option<()> {
        match tag {
            ENUM_TAG => body.skip(ENUM_SIZE),
            CLASS_TAG => {
                let descriptor = self.pool.utf8(body.index()?)?;
                if let Some(access) = access {
                    self.descriptor(access, descriptor);
                }
                Some(())
            }
            ANNOTATION_TAG => self.annotation(access, body),
            ARRAY_TAG => (0..body.index()?).try_for_each(|_| {
                let tag = body.u1()?;
                self.value(access, tag, body)
            }),
            _ => body.skip(INDEX_SIZE),
        }
    }

    pub(super) fn type_annotations(&mut self, access: Access, body: &mut Cursor<'s>) -> Option<()> {
        (0..body.index()?).try_for_each(|_| {
            let target = body.u1()?;
            let size = if LOCAL_VARIABLE_TARGETS.contains(&target) {
                body.index()? * LOCAL_VARIABLE_SIZE
            } else {
                TARGET_SIZES
                    .iter()
                    .find(|&&(first, last, _)| (first..=last).contains(&target))
                    .map(|&(.., size)| size)?
            };
            body.skip(size)?;
            let path = usize::from(body.u1()?);
            body.skip(path * PATH_ENTRY_SIZE)?;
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
            if tag != ENUM_TAG {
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
