use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

use super::config::{
    CLASSES_DIRECTORY, LIB_DIRECTORY, MODE_LIMIT, NO_PERMISSION, NUMERIC_LENGTH, NUMERIC_PREFIX, OCTAL,
    PERMISSION_FLAGS, SYMBOLIC_LENGTH,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Permissions(u32);

impl Permissions {
    #[must_use]
    pub const fn new(mode: u32) -> Self {
        Self(mode)
    }

    #[must_use]
    pub const fn mode(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Error)]
#[error("'{value}' isn't a proper Unix permission. {reason}")]
pub struct PermissionsError {
    value: String,
    reason: Reason,
}

#[derive(Debug, Error)]
enum Reason {
    #[error("Trimmed length must be either 3 (for numeric notation) or 9 (for symbolic notation).")]
    Length,
    #[error("Can't be parsed as octal number.")]
    Octal,
    #[error("{0} is not a valid unix numeric permission from the range of [0, 512)")]
    Range(i32),
    #[error("'{symbol}' is not a valid Unix permission {name} flag, must be '{flag}' or '-'.")]
    Flag {
        symbol: char,
        name: &'static str,
        flag: char,
    },
}

impl TryFrom<String> for Permissions {
    type Error = PermissionsError;

    fn try_from(value: String) -> Result<Self, PermissionsError> {
        match parse(&value) {
            Ok(mode) => Ok(Self(mode)),
            Err(reason) => Err(PermissionsError { value, reason }),
        }
    }
}

fn parse(text: &str) -> Result<u32, Reason> {
    let trimmed = text.trim_matches(|c: char| c <= ' ');
    let normalized = trimmed
        .strip_prefix(NUMERIC_PREFIX)
        .filter(|_| trimmed.chars().count() == NUMERIC_LENGTH + 1)
        .unwrap_or(trimmed);
    match normalized.chars().count() {
        NUMERIC_LENGTH => {
            let mode = i32::from_str_radix(normalized, OCTAL).map_err(|_| Reason::Octal)?;
            u32::try_from(mode)
                .ok()
                .filter(|_| mode < MODE_LIMIT)
                .ok_or(Reason::Range(mode))
        }
        SYMBOLIC_LENGTH => {
            normalized
                .chars()
                .zip(PERMISSION_FLAGS.iter().cycle())
                .try_fold(0, |mode, (symbol, &(flag, name))| match symbol {
                    NO_PERMISSION => Ok(mode << 1),
                    _ if symbol == flag => Ok((mode << 1) | 1),
                    _ => Err(Reason::Flag { symbol, name, flag }),
                })
        }
        _ => Err(Reason::Length),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Select {
    #[default]
    All,
    Classpath,
    Renamed(&'static str),
}

impl Select {
    #[must_use]
    pub const fn encoded(self) -> (u8, Option<&'static str>) {
        match self {
            Self::All => (0, None),
            Self::Classpath => (1, None),
            Self::Renamed(name) => (2, Some(name)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    sources: usize,
    destination: String,
    select: Select,
    file: Option<Permissions>,
    directory: Option<Permissions>,
}

impl Spec {
    pub(crate) fn arranged(&self, mut roots: Vec<PathBuf>) -> Vec<PathBuf> {
        if self.select == Select::Classpath {
            roots.sort_by_cached_key(|root| !root.is_dir());
        }
        roots
    }

    pub(crate) fn placed(&self, directory: bool, relative: &Path) -> PathBuf {
        let destination = Path::new(&self.destination);
        match self.select {
            Select::All => destination.join(relative),
            Select::Classpath if directory => destination.join(CLASSES_DIRECTORY).join(relative),
            Select::Classpath => destination.join(LIB_DIRECTORY).join(relative),
            Select::Renamed(name) => destination.join(name),
        }
    }

    #[must_use]
    pub fn destination(&self) -> &str {
        &self.destination
    }

    #[must_use]
    pub const fn select(&self) -> Select {
        self.select
    }

    #[must_use]
    pub const fn permissions(&self) -> (Option<Permissions>, Option<Permissions>) {
        (self.file, self.directory)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents<S> {
    sources: Vec<S>,
    specs: Vec<Spec>,
}

impl<S> AsRef<[S]> for Contents<S> {
    fn as_ref(&self) -> &[S] {
        &self.sources
    }
}

impl<S> Default for Contents<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Contents<S> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sources: Vec::new(),
            specs: Vec::new(),
        }
    }

    pub fn push<E>(
        &mut self,
        (destination, select): (String, Select),
        (file, directory): (Option<Permissions>, Option<Permissions>),
        sources: impl IntoIterator<Item = Result<S, E>>,
    ) -> Result<usize, E> {
        let start = self.sources.len();
        sources
            .into_iter()
            .try_for_each(|source| source.map(|source| self.sources.push(source)))?;
        self.specs.push(Spec {
            sources: self.sources.len() - start,
            destination,
            select,
            file,
            directory,
        });
        Ok(self.specs.len() - 1)
    }

    #[must_use]
    pub fn spec(&self, index: usize) -> Option<&Spec> {
        self.specs.get(index)
    }

    pub fn specs(&self) -> impl ExactSizeIterator<Item = (&Spec, &[S])> {
        let mut rest = self.sources.as_slice();
        self.specs.iter().map(move |spec| {
            let (own, tail) = rest.split_at(spec.sources);
            rest = tail;
            (spec, own)
        })
    }
}
