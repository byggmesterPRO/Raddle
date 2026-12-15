use std::str;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use super::{
    config::{ACCESSIBLE_USE, USE_SEPARATOR},
    names::Names,
    visitor::Access,
};

pub(crate) type Set<'a> = FxHashSet<&'a str>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Classes<'a> {
    #[serde(borrow)]
    pub(crate) private: Set<'a>,
    #[serde(borrow)]
    pub(crate) accessible: Set<'a>,
}

/// The classes that use each class's constants, as the compiler saw them: it copies the values into their class
/// files, which do not say where a value came from.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Uses<'a>(#[serde(borrow)] FxHashMap<&'a str, Classes<'a>>);

impl<'a> Classes<'a> {
    pub(crate) fn visit(&self, mut visit: impl FnMut(Access, &'a str)) {
        self.private.iter().for_each(|&class| visit(Access::Private, class));
        self.accessible
            .iter()
            .for_each(|&class| visit(Access::Accessible, class));
    }

    pub(crate) fn into_all(self) -> impl Iterator<Item = &'a str> {
        self.private.into_iter().chain(self.accessible)
    }
}

impl<'a> Uses<'a> {
    /// Reads `origin ±user` lines; `None` when a line is anything else, as a use missed is a class left stale.
    pub(crate) fn read(names: &mut Names<'a>, lines: &[u8]) -> Option<Self> {
        str::from_utf8(lines)
            .ok()?
            .lines()
            .try_fold(Self::default(), |mut uses, line| {
                let (origin, user) = line.split_once(USE_SEPARATOR)?;
                let (sign, user) = user.split_at_checked(1)?;
                let users = uses.0.entry(names.intern(origin)).or_default();
                let users = if sign == ACCESSIBLE_USE {
                    &mut users.accessible
                } else {
                    &mut users.private
                };
                users.insert(names.intern(user));
                Some(uses)
            })
    }

    /// Adds the `previous` uses that still hold: those between classes that were not `compiled` again.
    pub(crate) fn merged(mut self, previous: Self, compiled: &Set<'a>) -> Self {
        previous
            .0
            .into_iter()
            .filter(|(origin, _)| !compiled.contains(origin))
            .for_each(|(origin, users)| {
                let merged = self.0.entry(origin).or_default();
                let kept = |user: &&'a str| !compiled.contains(user);
                merged.private.extend(users.private.into_iter().filter(kept));
                merged.accessible.extend(users.accessible.into_iter().filter(kept));
            });
        self
    }

    pub(crate) fn users(&self, origin: &str, visit: impl FnMut(Access, &'a str)) {
        if let Some(users) = self.0.get(origin) {
            users.visit(visit);
        }
    }

    pub(crate) fn origins(&self) -> impl Iterator<Item = &'a str> {
        self.0.keys().copied()
    }
}
