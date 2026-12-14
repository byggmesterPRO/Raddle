use serde::Deserialize;
use thiserror::Error;

use super::config::{
    MODE_LIMIT, NO_PERMISSION, NUMERIC_LENGTH, NUMERIC_PREFIX, OCTAL, PERMISSION_FLAGS, SYMBOLIC_LENGTH,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Permissions(u32);

impl Permissions {
    #[must_use]
    pub const fn new(mode: u32) -> Self {
        Self(mode)
    }

    pub(crate) const fn mode(self) -> u32 {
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
        SYMBOLIC_LENGTH => normalized
            .chars()
            .zip(PERMISSION_FLAGS.iter().cycle())
            .try_fold(0, |mode, (symbol, &(flag, name))| match symbol {
                NO_PERMISSION => Ok(mode << 1),
                _ if symbol == flag => Ok((mode << 1) | 1),
                _ => Err(Reason::Flag { symbol, name, flag }),
            }),
        _ => Err(Reason::Length),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Spec {
    sources: usize,
    destination: String,
    file: Option<Permissions>,
    directory: Option<Permissions>,
}

impl Spec {
    #[must_use]
    pub const fn new(
        sources: usize,
        destination: String,
        (file, directory): (Option<Permissions>, Option<Permissions>),
    ) -> Self {
        Self {
            sources,
            destination,
            file,
            directory,
        }
    }

    #[must_use]
    pub fn destination(&self) -> &str {
        &self.destination
    }

    #[must_use]
    pub const fn permissions(&self) -> (Option<Permissions>, Option<Permissions>) {
        (self.file, self.directory)
    }
}

pub fn sources<'a, T>(specs: &'a [Spec], from: &'a [T]) -> impl Iterator<Item = (&'a Spec, &'a [T])> {
    specs.iter().scan(from, |rest, spec| {
        let all: &'a [T] = rest;
        let (own, tail) = all.split_at(spec.sources.min(all.len()));
        *rest = tail;
        Some((spec, own))
    })
}
