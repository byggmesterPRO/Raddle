use std::borrow::Cow;

use rustc_hash::FxHashMap;

use super::{
    Cause, Digest,
    class_set::{ClassSet, Classes, Dependents, Set},
    names::Names,
    visitor::ClassAnalysis,
};

#[derive(Default)]
pub(crate) struct Accumulator<'a> {
    seen: FxHashMap<&'a str, Digest>,
    all: FxHashMap<&'a str, Cause<'a>>,
    private: FxHashMap<&'a str, Set<'a>>,
    accessible: FxHashMap<&'a str, Set<'a>>,
    constants: FxHashMap<&'a str, Cow<'a, [u64]>>,
    origins: FxHashMap<&'a str, &'a str>,
    cause: Option<Cause<'a>>,
}

impl<'a> Accumulator<'a> {
    pub(crate) fn add(&mut self, names: &mut Names<'a>, class: &ClassAnalysis<'_>, digest: Digest, abi: bool) {
        let name = names.intern(class.name);
        if self.seen.contains_key(name) {
            return;
        }
        self.seen.insert(name, digest);
        if !class.constants.is_empty() {
            self.constants
                .insert(name, Cow::Borrowed(names.constants(&class.constants)));
        }
        if let Some(source) = class.source.filter(|_| !abi) {
            self.origins.insert(name, names.intern(source));
        }
        if let Some(reason) = class.reason {
            self.all.insert(name, names.cause(reason));
            self.private.remove(name);
            self.accessible.remove(name);
        }
        let private: &[&str] = if abi { &[] } else { &class.private };
        let all = &self.all;
        [(&mut self.private, private), (&mut self.accessible, &class.accessible[..])]
            .into_iter()
            .for_each(|(dependents, dependencies)| {
                dependencies
                    .iter()
                    .filter(|&&dependency| dependency != class.name && !all.contains_key(dependency))
                    .for_each(|&dependency| {
                        dependents.entry(names.intern(dependency)).or_default().insert(name);
                    });
            });
    }

    pub(crate) fn fail(&mut self, cause: Cause<'a>) {
        self.cause = Some(cause);
    }

    pub(crate) fn finish(self) -> ClassSet<'a> {
        let Self {
            seen,
            all,
            mut private,
            accessible,
            constants,
            origins,
            cause,
        } = self;
        if cause.is_some() {
            return ClassSet::new(Default::default(), Default::default(), cause);
        }
        let mut dependents = all
            .into_iter()
            .map(|(class, cause)| (class, Err(cause)))
            .collect::<FxHashMap<_, Dependents>>();
        dependents.extend(accessible.into_iter().map(|(class, accessible)| {
            let private = private.remove(class).unwrap_or_default();
            (class, Ok(Classes { private, accessible }))
        }));
        dependents.extend(private.into_iter().map(|(class, private)| {
            let accessible = Set::default();
            (class, Ok(Classes { private, accessible }))
        }));
        ClassSet::new((seen, dependents), (constants, origins), None)
    }
}
