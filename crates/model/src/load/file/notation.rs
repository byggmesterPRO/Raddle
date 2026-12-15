use std::{convert, fmt, marker::PhantomData, ops::Range};

use miette::SourceSpan;
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor, value::MapAccessDeserializer},
};
use toml::Spanned;

use super::{FilePattern, FileSource, Reference, ReferenceError, Resolve};

pub type Notations = Option<Vec<FileNotation<String>>>;

pub type Patterns = Option<Vec<FileNotation<FilePattern>>>;

#[derive(Debug)]
pub struct Unresolved {
    pub reason: ReferenceError,
    pub span: SourceSpan,
}

#[derive(Debug)]
pub enum FileNotation<T> {
    Pattern(T),
    Wired(Wiring),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wiring {
    Outputs(Reference),
    Configuration(Reference),
    #[serde(skip)]
    Excluding(Reference, Reference),
}

struct NotationVisitor<T>(PhantomData<T>);

impl<'de, T: TryFrom<String, Error: fmt::Display>> Visitor<'de> for NotationVisitor<T> {
    type Value = FileNotation<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a file pattern, or a table with `outputs` or `configuration`")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
        self.visit_string(text.to_owned())
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Self::Value, E> {
        T::try_from(text).map(FileNotation::Pattern).map_err(E::custom)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        Wiring::deserialize(MapAccessDeserializer::new(map)).map(FileNotation::Wired)
    }
}

impl<'de, T: TryFrom<String, Error: fmt::Display>> Deserialize<'de> for FileNotation<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NotationVisitor(PhantomData))
    }
}

impl<T> FileNotation<T> {
    pub(super) fn outputs(task: &str) -> Self {
        Self::Wired(Wiring::Outputs(Spanned::new(Range::default(), task.to_owned())))
    }

    pub(super) fn configuration(name: &str) -> Self {
        Self::Wired(Wiring::Configuration(Spanned::new(Range::default(), name.to_owned())))
    }

    pub(super) fn excluding(name: &str, excluded: &str) -> Self {
        let reference = |name: &str| Spanned::new(Range::default(), name.to_owned());
        Self::Wired(Wiring::Excluding(reference(name), reference(excluded)))
    }

    pub(super) fn source(
        self,
        pattern: impl FnOnce(T) -> FilePattern,
        resolver: &impl Resolve,
    ) -> Result<FileSource, Unresolved> {
        match self {
            Self::Pattern(text) => Ok(FileSource::Pattern(pattern(text))),
            Self::Wired(Wiring::Outputs(task)) => resolver.task(&task).map(FileSource::Outputs),
            Self::Wired(Wiring::Configuration(configuration)) => resolver
                .configuration(&configuration)
                .map(|configuration| FileSource::Configuration(configuration, None)),
            Self::Wired(Wiring::Excluding(configuration, excluded)) => Ok(FileSource::Configuration(
                resolver.configuration(&configuration)?,
                Some(resolver.configuration(&excluded)?),
            )),
        }
    }
}

pub fn files(notations: Notations, resolver: &impl Resolve) -> Result<Vec<FileSource>, Unresolved> {
    notations
        .into_iter()
        .flatten()
        .map(|notation| notation.source(FilePattern::path, resolver))
        .collect()
}

pub fn patterns(notations: Patterns, resolver: &impl Resolve) -> Result<Vec<FileSource>, Unresolved> {
    notations
        .into_iter()
        .flatten()
        .map(|notation| notation.source(convert::identity, resolver))
        .collect()
}
