use std::{borrow::Borrow, marker::PhantomData};

use itertools::Itertools;
use serde::Deserialize;
use thiserror::Error;

use super::config::{FORBIDDEN, FORBIDDEN_AT_EDGE};

pub trait Noun {
    const DESCRIPTION: &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Task {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Project {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Configuration {}

impl Noun for Task {
    const DESCRIPTION: &'static str = "task name";
}

impl Noun for Project {
    const DESCRIPTION: &'static str = "project name";
}

impl Noun for Configuration {
    const DESCRIPTION: &'static str = "configuration name";
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String", bound = "N: Noun")]
pub struct Name<N> {
    text: String,
    noun: PhantomData<N>,
}

impl<N: Noun> Name<N> {
    #[must_use]
    pub fn into_string(self) -> String {
        self.text
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl<N> Borrow<str> for Name<N> {
    fn borrow(&self) -> &str {
        &self.text
    }
}

impl<N: Noun> TryFrom<String> for Name<N> {
    type Error = NameError;

    fn try_from(text: String) -> Result<Self, NameError> {
        validate(&text, N::DESCRIPTION).map(|()| Self {
            text,
            noun: PhantomData,
        })
    }
}

#[derive(Debug, Error)]
pub enum NameError {
    #[error("The {0} must not be empty.")]
    Empty(&'static str),
    #[error(
        "The {description} '{name}' must not contain any of the following characters: [{}].",
        FORBIDDEN.iter().format(", ")
    )]
    Forbidden { description: &'static str, name: String },
    #[error("The {description} '{name}' must not start or end with a '{FORBIDDEN_AT_EDGE}'.")]
    Edge { description: &'static str, name: String },
    #[error("Included build '{0}' does not exist.")]
    MissingBuild(String),
    #[error("Included build '{0}' is not a directory.")]
    BuildNotDirectory(String),
    #[error("Included build {0} has build name 'buildSrc' which cannot be used as it is a reserved name.")]
    ReservedBuild(String),
    #[error("Included build {dir} has build path {path} which is the same as included build {existing}")]
    SamePath {
        dir: String,
        path: String,
        existing: String,
    },
    #[error("Included build in {dir} has name '{name}' which is the same as a project of the main build.")]
    ProjectName { dir: String, name: String },
}

pub fn validate(name: &str, description: &'static str) -> Result<(), NameError> {
    let owned = || name.to_owned();
    if name.is_empty() {
        Err(NameError::Empty(description))
    } else if name.contains(FORBIDDEN) {
        Err(NameError::Forbidden {
            description,
            name: owned(),
        })
    } else if name.starts_with(FORBIDDEN_AT_EDGE) || name.ends_with(FORBIDDEN_AT_EDGE) {
        Err(NameError::Edge {
            description,
            name: owned(),
        })
    } else {
        Ok(())
    }
}
