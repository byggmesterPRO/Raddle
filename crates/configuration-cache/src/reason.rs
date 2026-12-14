use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt::{self, Display, Write},
    path::{Component, MAIN_SEPARATOR, Path},
};

use super::{
    config::{
        ADDED, CHANGED, CURRENT_DIR, FILE_CHANGED, FILE_REMOVED, FILE_REPLACED, LAST_SEPARATOR, LIST_SEPARATOR,
        ORDINAL_BASE, ORDINAL_CENTURY, ORDINAL_EXCEPTIONS, ORDINAL_SUFFIXES, PAIR_SEPARATOR, REMOVED,
        USER_HOME_CHANGED,
    },
    record::{FileState, Pairs},
};

#[derive(Debug)]
pub enum Reason<'a> {
    File(Cow<'a, str>, FileState),
    InitScripts {
        script: Cow<'a, str>,
        more: usize,
        listed: Listed,
    },
    InitScript(Cow<'a, str>),
    InitScriptContent(usize, Cow<'a, str>),
    UserHome,
    Properties(Snapshot<'a>, Changes<'a>),
}

#[derive(Debug, Clone, Copy)]
pub enum Listed {
    Added,
    Removed,
}

#[derive(Debug, Clone, Copy)]
pub enum Snapshot<'a> {
    Gradle,
    System(&'a str),
    Environment(&'a str),
}

#[derive(Debug, Clone, Copy)]
pub struct Changes<'a> {
    pub prefix: &'a str,
    pub old: Pairs<'a>,
    pub now: &'a BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Changed,
    Added,
    Removed,
}

impl Reason<'_> {
    pub fn display(&self, root: &Path) -> impl Display {
        fmt::from_fn(move |f| match self {
            Self::File(file, state) => {
                let change = match state {
                    FileState::RegularFile(_) => FILE_CHANGED,
                    FileState::Directory => FILE_REPLACED,
                    FileState::Missing => FILE_REMOVED,
                };
                write!(f, "file '{}' {change}", relative(Path::new(&**file), root))
            }
            Self::InitScripts { script, more, listed } => {
                let script = relative(Path::new(&**script), root);
                let verb = match listed {
                    Listed::Added => ADDED,
                    Listed::Removed => REMOVED,
                };
                match more {
                    0 => write!(f, "init script '{script}' has been {verb}"),
                    more => write!(f, "init script '{script}' and {more} more have been {verb}"),
                }
            }
            Self::InitScript(script) => write!(f, "init script '{}' has changed", relative(Path::new(&**script), root)),
            Self::InitScriptContent(position, script) => write!(
                f,
                "content of {} init script, '{}', has changed",
                ordinal(*position),
                relative(Path::new(&**script), root)
            ),
            Self::UserHome => f.write_str(USER_HOME_CHANGED),
            Self::Properties(Snapshot::Gradle, changes) => {
                write!(f, "the set of Gradle properties has changed: {changes}")
            }
            Self::Properties(Snapshot::System(prefix), changes) => {
                write!(
                    f,
                    "the set of system properties prefixed by '{prefix}' has changed: {changes}"
                )
            }
            Self::Properties(Snapshot::Environment(prefix), changes) => {
                write!(
                    f,
                    "the set of environment variables prefixed by '{prefix}' has changed: {changes}"
                )
            }
        })
    }
}

impl<'a> Changes<'a> {
    pub fn differ(self) -> bool {
        !self
            .old
            .iter()
            .eq(self.now.iter().map(|(name, value)| (name.as_str(), value.as_str())))
    }

    fn names(self, kind: Kind) -> impl Iterator<Item = &'a str> + Clone {
        let Self { old, now, .. } = self;
        let previous = old.iter().filter(move |&(name, value)| match kind {
            Kind::Changed => now.get(name).is_some_and(|current| current.as_str() != value),
            Kind::Removed => !now.contains_key(name),
            Kind::Added => false,
        });
        let added = now
            .keys()
            .filter(move |name| kind == Kind::Added && !old.iter().any(|(previous, _)| previous == name.as_str()));
        previous.map(|(name, _)| name).chain(added.map(String::as_str))
    }

    fn piece(self, kind: Kind) -> impl Display {
        fmt::from_fn(move |f| {
            let names = self.names(kind);
            let many = names.clone().nth(1).is_some();
            let prefix = self.prefix;
            let list = oxford(names.map(move |name| fmt::from_fn(move |f| write!(f, "'{prefix}{name}'"))));
            let verb = match kind {
                Kind::Changed => CHANGED,
                Kind::Added => ADDED,
                Kind::Removed => REMOVED,
            };
            match (kind, many) {
                (Kind::Changed, false) => write!(f, "the value of {list} was {verb}"),
                (Kind::Changed, true) => write!(f, "the values of {list} were {verb}"),
                (_, false) => write!(f, "{list} was {verb}"),
                (_, true) => write!(f, "{list} were {verb}"),
            }
        })
    }
}

impl Display for Changes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let changes = *self;
        let pieces = [Kind::Changed, Kind::Added, Kind::Removed]
            .into_iter()
            .filter(move |&kind| changes.names(kind).next().is_some())
            .map(move |kind| changes.piece(kind));
        write!(f, "{}", oxford(pieces))
    }
}

fn oxford<T: Display>(items: impl Iterator<Item = T> + Clone) -> impl Display {
    fmt::from_fn(move |f| {
        let count = items.clone().count();
        items.clone().enumerate().try_for_each(|(index, item)| {
            let separator = match index {
                0 => "",
                _ if count == 2 => PAIR_SEPARATOR,
                _ if index + 1 == count => LAST_SEPARATOR,
                _ => LIST_SEPARATOR,
            };
            write!(f, "{separator}{item}")
        })
    })
}

fn ordinal(value: usize) -> impl Display {
    let suffix = if ORDINAL_EXCEPTIONS.contains(&(value % ORDINAL_CENTURY)) {
        ORDINAL_SUFFIXES[0]
    } else {
        ORDINAL_SUFFIXES[value % ORDINAL_BASE]
    };
    fmt::from_fn(move |f| write!(f, "{value}{suffix}"))
}

fn relative<'p>(target: &'p Path, base: &'p Path) -> impl Display {
    fmt::from_fn(move |f| {
        let common = target
            .components()
            .zip(base.components())
            .take_while(|(target, base)| target == base)
            .count();
        let parts = base
            .components()
            .skip(common)
            .map(|_| Component::ParentDir)
            .chain(target.components().skip(common));
        if parts.clone().next().is_none() {
            return f.write_str(CURRENT_DIR);
        }
        parts.enumerate().try_for_each(|(index, part)| {
            if index > 0 {
                f.write_char(MAIN_SEPARATOR)?;
            }
            write!(f, "{}", part.as_os_str().display())
        })
    })
}
