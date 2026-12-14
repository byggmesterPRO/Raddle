use std::{
    borrow::Cow,
    fs::{self, File},
    path::Path,
};

use blake3::Hasher;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum Record<'a> {
    InitScripts(usize),
    GradleEnvironment(#[serde(borrow)] Option<&'a str>),
    StartParameterProjectProperties(usize),
    SystemPropertiesPrefixedBy(&'a str, usize),
    EnvironmentVariablesPrefixedBy(&'a str, usize),
    InputFile(#[serde(borrow)] InputFile<'a>),
    TaskGraph([u8; 32]),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InputFile<'a> {
    #[serde(borrow)]
    pub file: Cow<'a, str>,
    pub state: FileState,
}

impl<'a> InputFile<'a> {
    pub fn of(path: &'a Path) -> Self {
        Self {
            file: path.to_string_lossy(),
            state: FileState::of(path),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileState {
    Missing,
    Directory,
    RegularFile([u8; 32]),
}

impl FileState {
    pub fn of(path: &Path) -> Self {
        match fs::metadata(path) {
            Err(_) => Self::Missing,
            Ok(metadata) if metadata.is_dir() => Self::Directory,
            Ok(_) => File::open(path)
                .and_then(|file| {
                    Hasher::new()
                        .update_reader(file)
                        .map(|hasher| Self::RegularFile(*hasher.finalize().as_bytes()))
                })
                .unwrap_or(Self::Missing),
        }
    }
}

pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn take<T: Deserialize<'a>>(&mut self) -> postcard::Result<T> {
        let (value, rest) = postcard::take_from_bytes(self.bytes)?;
        self.bytes = rest;
        Ok(value)
    }

    pub fn pairs(&mut self, count: usize) -> postcard::Result<Pairs<'a>> {
        let start = self.bytes;
        (0..count).try_for_each(|_| self.take::<(&str, &str)>().map(drop))?;
        Ok(Pairs {
            count,
            bytes: &start[..start.len() - self.bytes.len()],
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Pairs<'a> {
    count: usize,
    bytes: &'a [u8],
}

impl<'a> Pairs<'a> {
    pub fn iter(self) -> impl Iterator<Item = (&'a str, &'a str)> + Clone {
        (0..self.count).scan(self.bytes, |bytes, _| {
            let (pair, rest) = postcard::take_from_bytes::<(&str, &str)>(*bytes).ok()?;
            *bytes = rest;
            Some(pair)
        })
    }
}
