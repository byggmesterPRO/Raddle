use std::{borrow::Cow, collections::hash_map::Entry, iter};

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use super::{
    Cause, Digest, Source,
    config::{INNER_CLASS_SEPARATOR, JAVA_EXTENSION, MODULE_INFO, PACKAGE_INFO, PACKAGE_SEPARATOR},
    visitor::Access,
};

pub(crate) type Set<'a> = FxHashSet<&'a str>;

pub(crate) type Dependents<'a> = Result<Classes<'a>, Cause<'a>>;

pub(crate) type Located<'a> = (&'a str, &'a str);

type Tables<'a> = (FxHashMap<&'a str, Cow<'a, [u64]>>, FxHashMap<&'a str, &'a str>);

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
    constants: FxHashMap<&'a str, Cow<'a, [u64]>>,
    #[serde(borrow)]
    origins: FxHashMap<&'a str, &'a str>,
    #[serde(borrow)]
    cause: Option<Cause<'a>>,
}

pub(crate) fn package(class: &str) -> &str {
    class.rsplit_once(PACKAGE_SEPARATOR).map_or("", |(package, _)| package)
}

pub(crate) fn located(relative: &str) -> Located<'_> {
    let (package, file) = relative.rsplit_once(PACKAGE_SEPARATOR).unwrap_or(("", relative));
    (package, file.strip_suffix(JAVA_EXTENSION).unwrap_or(file))
}

impl<'a> Classes<'a> {
    pub(crate) fn into_all(self) -> impl Iterator<Item = &'a str> {
        self.private.into_iter().chain(self.accessible)
    }
}

impl<'a> ClassSet<'a> {
    pub(crate) fn new(
        (hashes, dependents): (FxHashMap<&'a str, Digest>, FxHashMap<&'a str, Dependents<'a>>),
        (constants, origins): Tables<'a>,
        cause: Option<Cause<'a>>,
    ) -> Self {
        Self {
            hashes,
            dependents,
            constants,
            origins,
            cause,
        }
    }

    pub(crate) fn shadowed_by(mut self, earlier: Self) -> Self {
        let Self {
            hashes,
            dependents,
            constants,
            origins,
            cause,
        } = earlier;
        self.hashes.extend(hashes);
        self.constants.extend(constants);
        self.origins.extend(origins);
        dependents
            .into_iter()
            .for_each(|(class, found)| match self.dependents.entry(class) {
                Entry::Vacant(slot) => {
                    slot.insert(found);
                }
                Entry::Occupied(mut slot) => match found {
                    Err(cause) if slot.get().is_ok() => *slot.get_mut() = Err(cause),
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
        if let Some(prefix) = class.strip_suffix(PACKAGE_INFO) {
            let prefix = prefix.strip_suffix(PACKAGE_SEPARATOR).unwrap_or(prefix);
            self.hashes
                .keys()
                .filter(|class| package(class) == prefix)
                .for_each(|&class| visit(Access::Accessible, class));
            return Ok(());
        }
        match self.dependents.get(class) {
            Some(Err(cause)) => Err(*cause),
            Some(Ok(found)) => {
                found.private.iter().for_each(|&class| visit(Access::Private, class));
                found
                    .accessible
                    .iter()
                    .for_each(|&class| visit(Access::Accessible, class));
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(crate) fn constants(&self, class: &str) -> &[u64] {
        self.constants.get(class).map_or(&[][..], |constants| &**constants)
    }

    pub(crate) fn sourced<'s>(&'s self, (prefix, stem): Located<'s>) -> impl Iterator<Item = &'a str> + 's {
        self.origins
            .iter()
            .filter(move |&(&class, &origin)| located(origin).1 == stem && package(class) == prefix)
            .map(|(&class, _)| class)
    }

    pub(crate) fn sources_of(&self, class: &'a str) -> impl Iterator<Item = Located<'a>> {
        let prefix = package(class);
        let simple = class.rsplit_once(PACKAGE_SEPARATOR).map_or(class, |(_, simple)| simple);
        let origin = self.origins.get(class).map(|&origin| located(origin).1);
        let outer = simple
            .find(INNER_CLASS_SEPARATOR)
            .filter(|&at| at > 0 && origin.is_none())
            .and_then(|at| simple.get(..at));
        iter::once((prefix, origin.unwrap_or(simple))).chain(outer.map(|outer| (prefix, outer)))
    }

    pub(crate) fn locates(&self, sources: &[Source<'_>]) -> bool {
        sources.iter().all(|source| {
            let (prefix, stem) = located(source.relative);
            self.sourced((prefix, stem)).next().is_some()
                || self.origins.values().all(|&origin| located(origin).1 != stem)
        })
    }

    pub(crate) fn changed_since(&self, previous: &Self) -> Result<Set<'a>, Cause<'a>> {
        if let Some(cause) = self.cause.or(previous.cause) {
            return Err(cause);
        }
        let mut changed = Set::default();
        for &added in self
            .hashes
            .keys()
            .filter(|class| !previous.hashes.contains_key(**class))
        {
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
            ..
        } = self;
        let mut forward = FxHashMap::<&'a str, Vec<&'a str>>::default();
        dependents.iter().for_each(|(&class, found)| {
            if let Ok(found) = found {
                found
                    .accessible
                    .iter()
                    .for_each(|&dependent| forward.entry(dependent).or_default().push(class));
            }
        });
        let mut pending = Vec::new();
        pending.extend(
            dependents
                .iter()
                .filter(|(_, found)| found.is_err())
                .map(|(&class, _)| class),
        );
        pending.extend(hashes.keys().copied().filter(|class| class.ends_with(PACKAGE_INFO)));
        pending.extend(output.dependents.keys().copied());
        let mut used = Set::default();
        while let Some(class) = pending.pop() {
            if used.insert(class) {
                pending.extend(forward.get(class).into_iter().flatten().copied());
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
        Self::new((hashes, dependents), (constants, FxHashMap::default()), cause)
    }
}
