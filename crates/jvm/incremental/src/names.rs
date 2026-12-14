use bumpalo::Bump;
use rustc_hash::FxHashSet;

use super::Cause;

pub(crate) struct Names<'a> {
    arena: &'a Bump,
    interned: FxHashSet<&'a str>,
}

impl<'a> Names<'a> {
    pub(crate) fn new(arena: &'a Bump) -> Self {
        Self {
            arena,
            interned: FxHashSet::default(),
        }
    }

    pub(crate) fn intern(&mut self, name: &str) -> &'a str {
        if let Some(&interned) = self.interned.get(name) {
            return interned;
        }
        let interned: &'a str = self.arena.alloc_str(name);
        self.interned.insert(interned);
        interned
    }

    pub(crate) fn constants(&self, constants: &[u64]) -> &'a [u64] {
        self.arena.alloc_slice_copy(constants)
    }

    pub(crate) fn cause(&mut self, cause: Cause<'_>) -> Cause<'a> {
        match cause {
            Cause::Unavailable => Cause::Unavailable,
            Cause::Missing => Cause::Missing,
            Cause::Roots => Cause::Roots,
            Cause::ModuleInfo => Cause::ModuleInfo,
            Cause::Processing => Cause::Processing,
            Cause::Module(name) => Cause::Module(self.intern(name)),
            Cause::SourceRetention(name) => Cause::SourceRetention(self.intern(name)),
            Cause::Unanalyzable(name) => Cause::Unanalyzable(self.intern(name)),
            Cause::Constant(name) => Cause::Constant(self.intern(name)),
            Cause::Resource(name, change) => Cause::Resource(self.intern(name), change),
        }
    }
}
