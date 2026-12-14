mod annotations;
mod bootstrap;

use bumpalo::{
    Bump,
    collections::{String as ArenaString, Vec as ArenaVec},
};

use super::{
    Cause,
    class_file::{Cursor, Pool},
    config::{
        ANNOTATION_INTERFACE, ANNOTATION_TAG, ANNOTATIONS, ARRAY_TAG, BINARY_SEPARATOR, BOOTSTRAP_METHODS, CLASS,
        CLASS_DESC_OF, CLASS_TAG, CODE, CODE_HEADER_SIZE, CONSTANT, CONSTANT_BOOTSTRAPS_INVOKE, CONSTANT_VALUE,
        DYNAMIC, ENUM_SIZE, ENUM_TAG, HANDLER_SIZE, INDEX_SIZE, INVISIBLE_ANNOTATIONS, INVISIBLE_PARAMETER_ANNOTATIONS,
        INVISIBLE_TYPE_ANNOTATIONS, INVOKE_DYNAMIC, INVOKE_STATIC, LOCAL_VARIABLE_PREFIX, LOCAL_VARIABLE_SIZE,
        LOCAL_VARIABLE_SUFFIX, LOCAL_VARIABLE_TABLE, LOCAL_VARIABLE_TARGETS, LOCAL_VARIABLE_TYPE_TABLE, MAGIC,
        METHOD_HANDLE, MODULE, MODULE_ATTRIBUTE, Member, NAME_AND_TYPE, PACKAGE_SEPARATOR, PARAMETER_ANNOTATIONS,
        PATH_ENTRY_SIZE, PLATFORM_PREFIX, PRIVATE, RETENTION, RETENTION_POLICY, SIGNATURE, SOURCE_FILE,
        SOURCE_RETENTION, STRING, TARGET_SIZES, TYPE_ANNOTATIONS, VERSION_SIZE,
    },
    types,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Accessible,
    Private,
}

pub(crate) struct ClassAnalysis<'s> {
    pub(crate) name: &'s str,
    pub(crate) private: ArenaVec<'s, &'s str>,
    pub(crate) accessible: ArenaVec<'s, &'s str>,
    pub(crate) reason: Option<Cause<'s>>,
    pub(crate) constants: ArenaVec<'s, u64>,
    pub(crate) source: Option<&'s str>,
}

struct Visitor<'s> {
    pool: Pool<'s>,
    arena: &'s Bump,
    own: &'s str,
    private: ArenaVec<'s, &'s str>,
    accessible: ArenaVec<'s, &'s str>,
    constants: ArenaVec<'s, u64>,
    reason: Option<Cause<'s>>,
    module: Option<&'s str>,
    annotation: bool,
    bootstrap: &'s [Cursor<'s>],
    source: Option<&'s str>,
}

impl Access {
    const fn of(flags: u16) -> Self {
        if flags & PRIVATE == 0 {
            Self::Accessible
        } else {
            Self::Private
        }
    }
}

pub(crate) fn analyze<'s>(bytes: &'s [u8], arena: &'s Bump) -> Option<ClassAnalysis<'s>> {
    let mut cursor = Cursor::new(bytes);
    (cursor.u4()? == MAGIC).then_some(())?;
    cursor.skip(VERSION_SIZE)?;
    let pool = Pool::read(&mut cursor, arena)?;
    let header = Access::of(cursor.u2()?);
    let mut visitor = Visitor {
        pool,
        arena,
        own: pool.named(cursor.index()?, CLASS)?,
        private: ArenaVec::new_in(arena),
        accessible: ArenaVec::new_in(arena),
        constants: ArenaVec::new_in(arena),
        reason: None,
        module: None,
        annotation: false,
        bootstrap: &[],
        source: None,
    };
    let superclass = cursor.index()?;
    if superclass > 0 {
        visitor.object(header, pool.named(superclass, CLASS)?);
    }
    let interfaces = cursor.index()?;
    (0..interfaces).try_for_each(|_| {
        let interface = pool.named(cursor.index()?, CLASS)?;
        visitor.annotation = interfaces == 1 && interface == ANNOTATION_INTERFACE;
        visitor.object(header, interface);
        Some(())
    })?;
    (0..cursor.index()?).try_for_each(|_| visitor.field(&mut cursor))?;
    (0..cursor.index()?).try_for_each(|_| visitor.method(&mut cursor))?;
    visitor.class(&mut cursor, header)?;
    visitor.pooled()?;
    Some(visitor.finish())
}

impl<'s> Visitor<'s> {
    fn add(&mut self, access: Access, name: &'s str) {
        if !name.starts_with(PLATFORM_PREFIX) && name != self.own {
            match access {
                Access::Accessible => self.accessible.push(name),
                Access::Private => self.private.push(name),
            }
        }
    }

    fn object(&mut self, access: Access, name: &'s str) {
        types::object(name).for_each(|name| self.add(access, name));
    }

    fn descriptor(&mut self, access: Access, text: &'s str) {
        types::descriptor(text).for_each(|name| self.add(access, name));
    }

    fn signature(&mut self, access: Access, text: &'s str) {
        types::signature(text).for_each(|name| self.add(access, name));
    }

    fn attributes(
        &mut self,
        cursor: &mut Cursor<'s>,
        mut visit: impl FnMut(&mut Self, &'s str, Cursor<'s>) -> Option<()>,
    ) -> Option<()> {
        (0..cursor.index()?).try_for_each(|_| {
            let name = self.pool.utf8(cursor.index()?)?;
            let body = cursor.split()?;
            visit(self, name, body)
        })
    }

    fn signed(&mut self, access: Access, body: &mut Cursor<'s>) -> Option<()> {
        let text = self.pool.utf8(body.index()?)?;
        self.signature(access, text);
        Some(())
    }

    fn field(&mut self, cursor: &mut Cursor<'s>) -> Option<()> {
        let flags = cursor.u2()?;
        let name = self.pool.utf8(cursor.index()?)?;
        let descriptor = self.pool.utf8(cursor.index()?)?;
        let access = Access::of(flags);
        let constant = flags & CONSTANT == CONSTANT && access == Access::Accessible;
        self.descriptor(access, descriptor);
        self.attributes(cursor, |visitor, attribute, mut body| match attribute {
            SIGNATURE => visitor.signed(access, &mut body),
            CONSTANT_VALUE if constant => visitor.constant(name, body.index()?),
            ANNOTATIONS | INVISIBLE_ANNOTATIONS => visitor.annotations(Some(access), &mut body),
            TYPE_ANNOTATIONS | INVISIBLE_TYPE_ANNOTATIONS => visitor.type_annotations(access, &mut body),
            _ => Some(()),
        })
    }

    fn method(&mut self, cursor: &mut Cursor<'s>) -> Option<()> {
        let access = Access::of(cursor.u2()?);
        cursor.skip(INDEX_SIZE)?;
        let descriptor = self.pool.utf8(cursor.index()?)?;
        self.descriptor(access, descriptor);
        self.attributes(cursor, |visitor, attribute, mut body| match attribute {
            SIGNATURE => visitor.signed(access, &mut body),
            ANNOTATIONS | INVISIBLE_ANNOTATIONS => visitor.annotations(Some(access), &mut body),
            PARAMETER_ANNOTATIONS | INVISIBLE_PARAMETER_ANNOTATIONS => {
                (0..body.u1()?).try_for_each(|_| visitor.annotations(Some(access), &mut body))
            }
            TYPE_ANNOTATIONS | INVISIBLE_TYPE_ANNOTATIONS => visitor.type_annotations(access, &mut body),
            CODE => visitor.code(&mut body),
            _ => Some(()),
        })
    }

    fn code(&mut self, body: &mut Cursor<'s>) -> Option<()> {
        body.skip(CODE_HEADER_SIZE)?;
        let length = usize::try_from(body.u4()?).ok()?;
        body.skip(length)?;
        let handlers = body.index()?;
        body.skip(handlers * HANDLER_SIZE)?;
        self.attributes(body, |visitor, attribute, mut table| match attribute {
            LOCAL_VARIABLE_TABLE => visitor.locals(&mut table, Self::descriptor),
            LOCAL_VARIABLE_TYPE_TABLE => visitor.locals(&mut table, Self::signature),
            _ => Some(()),
        })
    }

    fn locals(&mut self, table: &mut Cursor<'s>, add: fn(&mut Self, Access, &'s str)) -> Option<()> {
        (0..table.index()?).try_for_each(|_| {
            table.skip(LOCAL_VARIABLE_PREFIX)?;
            let text = self.pool.utf8(table.index()?)?;
            table.skip(LOCAL_VARIABLE_SUFFIX)?;
            add(self, Access::Private, text);
            Some(())
        })
    }

    fn constant(&mut self, name: &str, index: usize) -> Option<()> {
        let (tag, value) = self.pool.constant(index)?;
        let digest = blake3::Hasher::new()
            .update(name.as_bytes())
            .update(&[tag])
            .update(value)
            .finalize();
        self.constants
            .push(u64::from_le_bytes(*digest.as_bytes().first_chunk()?));
        Some(())
    }

    fn class(&mut self, cursor: &mut Cursor<'s>, header: Access) -> Option<()> {
        self.attributes(cursor, |visitor, attribute, mut body| match attribute {
            SIGNATURE => visitor.signed(header, &mut body),
            ANNOTATIONS | INVISIBLE_ANNOTATIONS => {
                (0..body.index()?).try_for_each(|_| visitor.class_annotation(&mut body))
            }
            MODULE_ATTRIBUTE => {
                let name = visitor.pool.named(body.index()?, MODULE)?;
                visitor.module = Some(name);
                visitor.reason = Some(Cause::Module(name));
                Some(())
            }
            BOOTSTRAP_METHODS => {
                visitor.bootstrap = visitor.methods(body)?;
                Some(())
            }
            SOURCE_FILE => {
                visitor.source = Some(visitor.pool.utf8(body.index()?)?);
                Some(())
            }
            _ => Some(()),
        })
    }

    fn finish(self) -> ClassAnalysis<'s> {
        let Self {
            own,
            mut private,
            mut accessible,
            constants,
            reason,
            module,
            source,
            ..
        } = self;
        accessible.sort_unstable();
        accessible.dedup();
        private.retain(|name| accessible.binary_search(name).is_err());
        private.sort_unstable();
        private.dedup();
        ClassAnalysis {
            name: module.unwrap_or(own),
            private,
            accessible,
            reason,
            constants,
            source,
        }
    }
}
