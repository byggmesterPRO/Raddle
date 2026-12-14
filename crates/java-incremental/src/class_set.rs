use std::collections::hash_map::Entry;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use super::{
    Cause, Digest,
    config::{MODULE_INFO, PACKAGE_INFO, PACKAGE_SEPARATOR},
    names::Names,
    visitor::{Access, ClassAnalysis},
};

pub(crate) type Set<'a> = FxHashSet<&'a str>;

pub(crate) type Dependents<'a> = Result<Classes<'a>, Cause<'a>>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Classes<'a> {
    #[serde(borrow)]
    pub(crate) private: Set<'a>,
    #[serde(borrow)]
    pub(crate) accessible: Set<'a>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ClassSet<'a> {
    #[serde(borrow)]
    hashes: FxHashMap<&'a str, Digest>,
    #[serde(borrow)]
    dependents: FxHashMap<&'a str, Dependents<'a>>,
    #[serde(borrow)]
    constants: FxHashMap<&'a str, Vec<u64>>,
    #[serde(borrow)]
    cause: Option<Cause<'a>>,
}

#[derive(Default)]
pub(crate) struct Accumulator<'a> {
    seen: FxHashMap<&'a str, Digest>,
    all: FxHashMap<&'a str, Cause<'a>>,
    private: FxHashMap<&'a str, Set<'a>>,
    accessible: FxHashMap<&'a str, Set<'a>>,
    constants: FxHashMap<&'a str, Vec<u64>>,
    cause: Option<Cause<'a>>,
}

impl<'a> Classes<'a> {
    pub(crate) fn into_all(self) -> impl Iterator<Item = &'a str> {
        self.private.into_iter().chain(self.accessible)
    }
}

impl<'a> ClassSet<'a> {
    pub(crate) fn shadowed_by(mut self, earlier: Self) -> Self {
        let Self {
            hashes,
            dependents,
            constants,
            cause,
        } = earlier;
        self.hashes.extend(hashes);
        self.constants.extend(constants);
        dependents
            .into_iter()
            .for_each(|(class, found)| match self.dependents.entry(class) {
                Entry::Vacant(slot) => {
                    slot.insert(found);
                }
                Entry::Occupied(mut slot) => match found {
                    Err(cause) if slot.get().is_ok() => {
                        slot.insert(Err(cause));
                    }
                    Err(_) => {}
                    Ok(found) => {
                        if let Ok(existing) = slot.get_mut() {
                            existing.private.extend(found.private);
                            existing.accessible.extend(found.accessible);
                        }
                    }
                },
            });
        self.cause = self.cause.or(cause);
        self
    }

    pub(crate) fn dependents(&self, class: &str, mut visit: impl FnMut(Access, &'a str)) -> Result<(), Cause<'a>> {
        if let Some(cause) = self.cause {
            return Err(cause);
        }
        if class == MODULE_INFO {
            return Err(Cause::ModuleInfo);
        }
        if let Some(package) = class.strip_suffix(PACKAGE_INFO) {
            let package = package.strip_suffix(PACKAGE_SEPARATOR).unwrap_or(package);
            self.hashes
                .keys()
                .filter(|class| class.rsplit_once(PACKAGE_SEPARATOR).map_or("", |(name, _)| name) == package)
                .for_each(|&class| visit(Access::Accessible, class));
            return Ok(());
        }
        match self.dependents.get(class) {
            Some(Err(cause)) => Err(*cause),
            Some(Ok(found)) => {
                found.private.iter().for_each(|&class| visit(Access::Private, class));
                found.accessible.iter().for_each(|&class| visit(Access::Accessible, class));
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(crate) fn constants(&self, class: &str) -> &[u64] {
        self.constants.get(class).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn changed_since(&self, previous: &Self) -> Result<Set<'a>, Cause<'a>> {
        if let Some(cause) = self.cause.or(previous.cause) {
            return Err(cause);
        }
        let mut changed = Set::default();
        for &added in self.hashes.keys().filter(|class| !previous.hashes.contains_key(**class)) {
            self.dependents(added, |_, _| {})?;
            if added.ends_with(PACKAGE_INFO) {
                changed.insert(added);
            }
        }
        for (&class, hash) in &previous.hashes {
            if self.hashes.get(class) != Some(hash) {
                self.dependents(class, |_, _| {})?;
                changed.insert(class);
            }
        }
        Ok(changed)
    }

    pub(crate) fn reduced(self, output: &Self) -> Self {
        if self.cause.is_some() {
            return self;
        }
        let Self {
            mut hashes,
            mut dependents,
            mut constants,
            cause,
        } = self;
        let mut used = dependents
            .iter()
            .filter(|(_, found)| found.is_err())
            .map(|(&class, _)| class)
            .chain(hashes.keys().copied().filter(|class| class.ends_with(PACKAGE_INFO)))
            .chain(output.dependents.keys().copied())
            .collect::<Set>();
        let mut grown = true;
        while grown {
            grown = false;
            for (&class, found) in &dependents {
                if let Ok(found) = found
                    && !used.contains(class)
                    && found.accessible.iter().any(|dependency| used.contains(dependency))
                {
                    used.insert(class);
                    grown = true;
                }
            }
        }
        used.extend(constants.keys().copied());
        hashes.retain(|class, _| used.contains(class));
        dependents.retain(|class, found| {
            hashes.contains_key(class)
                && match found {
                    Err(_) => true,
                    Ok(found) => {
                        found.private.clear();
                        found.accessible.retain(|dependency| used.contains(dependency));
                        !found.accessible.is_empty()
                    }
                }
        });
        constants.retain(|class, _| hashes.contains_key(class));
        Self {
            hashes,
            dependents,
            constants,
            cause,
        }
    }
}

impl<'a> Accumulator<'a> {
    pub(crate) fn add(&mut self, names: &mut Names<'a>, class: &ClassAnalysis<'_>, digest: Digest, abi: bool) {
        let name = names.intern(class.name);
        if self.seen.contains_key(name) {
            return;
        }
        self.seen.insert(name, digest);
        if !class.constants.is_empty() {
            self.constants.insert(name, class.constants.to_vec());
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
            cause,
        } = self;
        if cause.is_some() {
            return ClassSet {
                cause,
                ..ClassSet::default()
            };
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
        ClassSet {
            hashes: seen,
            dependents,
            constants,
            cause: None,
        }
    }
}
