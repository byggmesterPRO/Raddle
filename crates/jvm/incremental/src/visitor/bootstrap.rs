use super::{
    Access, ArenaString, ArenaVec, BINARY_SEPARATOR, CLASS, CLASS_DESC_OF, CONSTANT_BOOTSTRAPS_INVOKE, Cursor, DYNAMIC,
    INDEX_SIZE, INVOKE_DYNAMIC, INVOKE_STATIC, METHOD_HANDLE, Member, NAME_AND_TYPE, PACKAGE_SEPARATOR, STRING,
    Visitor,
};

impl<'s> Visitor<'s> {
    pub(super) fn pooled(&mut self) -> Option<()> {
        let pool = self.pool;
        pool.tags().try_for_each(|(index, tag)| {
            let mut entry = pool.entry(index, tag)?;
            match tag {
                CLASS => self.object(Access::Private, pool.utf8(entry.index()?)?),
                INVOKE_DYNAMIC | DYNAMIC => {
                    let bootstrap = entry.index()?;
                    let described = entry.index()?;
                    match self.described(bootstrap)? {
                        Some(name) => self.dotted(name),
                        None if tag == INVOKE_DYNAMIC => {
                            let mut signature = pool.entry(described, NAME_AND_TYPE)?;
                            signature.skip(INDEX_SIZE)?;
                            self.descriptor(Access::Private, pool.utf8(signature.index()?)?);
                        }
                        None => {}
                    }
                }
                _ => {}
            }
            Some(())
        })
    }

    pub(super) fn dotted(&mut self, name: &str) {
        let name = ArenaString::from_iter_in(
            name.chars()
                .map(|character| if character == BINARY_SEPARATOR { PACKAGE_SEPARATOR } else { character }),
            self.arena,
        )
        .into_bump_str();
        self.object(Access::Private, name);
    }

    pub(super) fn methods(&self, mut body: Cursor<'s>) -> Option<&'s [Cursor<'s>]> {
        let count = body.index()?;
        let mut methods = ArenaVec::with_capacity_in(count, self.arena);
        (0..count).try_for_each(|_| {
            methods.push(body);
            body.skip(INDEX_SIZE)?;
            let arguments = body.index()?;
            body.skip(arguments * INDEX_SIZE)
        })?;
        Some(methods.into_bump_slice())
    }

    pub(super) fn described(&self, bootstrap: usize) -> Option<Option<&'s str>> {
        let mut methods = *self.bootstrap.get(bootstrap)?;
        let method = methods.index()?;
        if methods.index()? != 2 || !self.handle(method, CONSTANT_BOOTSTRAPS_INVOKE)? {
            return Some(None);
        }
        let described = methods.index()?;
        let name = methods.index()?;
        if !self.handle(described, CLASS_DESC_OF)? {
            return Some(None);
        }
        Some(self.pool.named(name, STRING))
    }

    pub(super) fn handle(&self, index: usize, (reference, owner, name, descriptor): Member) -> Option<bool> {
        let Some(mut handle) = self.pool.entry(index, METHOD_HANDLE) else {
            return Some(false);
        };
        let kind = handle.u1()?;
        let Some(mut member) = self.pool.entry(handle.index()?, reference) else {
            return Some(false);
        };
        let class = self.pool.named(member.index()?, CLASS)?;
        let mut signature = self.pool.entry(member.index()?, NAME_AND_TYPE)?;
        let found = (self.pool.utf8(signature.index()?)?, self.pool.utf8(signature.index()?)?);
        Some(kind == INVOKE_STATIC && class == owner && found == (name, descriptor))
    }
}
