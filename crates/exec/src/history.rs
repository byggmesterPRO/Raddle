use std::{
    borrow::Cow,
    fmt, fs,
    io::ErrorKind,
    mem,
    path::{Path, PathBuf},
    time::SystemTime,
};

use derive_more::Display;
use itertools::{EitherOrBoth, Itertools};
use raddle_model::Path as TaskPath;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use super::{
    HistoryError,
    config::{HISTORY_FILE, STATE_DIR},
};

pub type Fingerprint = (PathBuf, [u8; 32]);

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    failed: bool,
    actions: [u8; 32],
    inputs: Vec<Fingerprint>,
    sources: Vec<Fingerprint>,
    outputs: Vec<Fingerprint>,
}

impl Record {
    pub fn produced(&self) -> impl Iterator<Item = &Path> {
        self.outputs.iter().map(|(path, _)| path.as_path())
    }

    pub const fn fail(&mut self) {
        self.failed = true;
    }
}

pub struct Snapshot {
    actions: [u8; 32],
    inputs: Vec<Fingerprint>,
    sources: Vec<Fingerprint>,
}

impl Snapshot {
    pub const fn new(actions: [u8; 32], inputs: Vec<Fingerprint>, sources: Vec<Fingerprint>) -> Self {
        Self {
            actions,
            inputs,
            sources,
        }
    }

    pub fn changes<'s>(
        &'s self,
        task: &'s TaskPath,
        previous: &'s Record,
        outputs: &'s [Fingerprint],
    ) -> impl Iterator<Item = Change<'s>> + Clone {
        let outputs = diff(&previous.outputs, outputs).map(|(path, kind)| Change::Output(path, kind));
        let added = |change: &Change| matches!(change, Change::Output(_, Kind::Added));
        let all = previous
            .failed
            .then_some(Change::Failed)
            .into_iter()
            .chain((previous.actions != self.actions).then_some(Change::Actions(task)))
            .chain(outputs.clone().filter(move |change| !added(change)))
            .chain(outputs.filter(added))
            .chain(inputs(Property::Inputs, &previous.inputs, &self.inputs))
            .chain(inputs(Property::Sources, &previous.sources, &self.sources));
        let first = all.clone().next().map(|change| mem::discriminant(&change));
        all.filter(move |change| Some(mem::discriminant(change)) == first)
    }

    pub fn record(self, outputs: Vec<Fingerprint>) -> Record {
        Record {
            failed: false,
            actions: self.actions,
            inputs: self.inputs,
            sources: self.sources,
            outputs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
pub enum Kind {
    #[display("has been added")]
    Added,
    #[display("has changed")]
    Modified,
    #[display("has been removed")]
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display)]
pub enum Property {
    #[display("inputs")]
    Inputs,
    #[display("sources")]
    Sources,
}

#[derive(Debug, Clone, Copy)]
pub enum Change<'s> {
    NoOutputs,
    RerunTasks,
    UpToDateWhen,
    NoHistory,
    Failed,
    Actions(&'s TaskPath),
    Output(&'s Path, Kind),
    Input(Property, &'s Path, Kind),
}

impl fmt::Display for Change<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::NoOutputs => f.write_str("Task has not declared any outputs despite executing actions."),
            Self::RerunTasks => f.write_str("Executed with '--rerun-tasks'."),
            Self::UpToDateWhen => f.write_str("Task.upToDateWhen is false."),
            Self::NoHistory => f.write_str("No history is available."),
            Self::Failed => f.write_str("Task has failed previously."),
            Self::Actions(task) => write!(f, "One or more additional actions for task '{task}' have changed."),
            Self::Output(path, kind) => write!(f, "Output property 'outputs' file {} {kind}.", path.display()),
            Self::Input(property, path, kind) => {
                write!(f, "Input property '{property}' file {} {kind}.", path.display())
            }
        }
    }
}

fn inputs<'s>(
    property: Property,
    previous: &'s [Fingerprint],
    current: &'s [Fingerprint],
) -> impl Iterator<Item = Change<'s>> + Clone {
    let changes = diff(previous, current).map(move |(path, kind)| Change::Input(property, path, kind));
    let removed = |change: &Change| matches!(change, Change::Input(_, _, Kind::Removed));
    changes
        .clone()
        .filter(move |change| !removed(change))
        .chain(changes.filter(removed))
}

fn diff<'s>(
    previous: &'s [Fingerprint],
    current: &'s [Fingerprint],
) -> impl Iterator<Item = (&'s Path, Kind)> + Clone {
    previous
        .iter()
        .merge_join_by(current, |(old, _), (new, _)| old.cmp(new))
        .filter_map(|pair| match pair {
            EitherOrBoth::Both((_, old), (path, new)) => (old != new).then_some((path.as_path(), Kind::Modified)),
            EitherOrBoth::Left((path, _)) => Some((path.as_path(), Kind::Removed)),
            EitherOrBoth::Right((path, _)) => Some((path.as_path(), Kind::Added)),
        })
}

#[derive(Debug, Default)]
pub enum Entry {
    #[default]
    Kept,
    Forgotten,
    Failed,
    Stored(Record),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHash {
    pub len: u64,
    pub modified: SystemTime,
    pub hash: [u8; 32],
}

pub type Tasks<'a> = FxHashMap<Cow<'a, str>, Record>;
pub type Files = FxHashMap<PathBuf, FileHash>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct History<'a> {
    pub tasks: Tasks<'a>,
    pub files: Files,
}

pub fn load(root: &Path) -> Result<(History<'static>, bool), HistoryError> {
    let path = location(root);
    match fs::read(&path) {
        Ok(bytes) => {
            Ok(postcard::from_bytes(&bytes).map_or_else(|_| (History::default(), true), |history| (history, false)))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok((History::default(), false)),
        Err(source) => Err(HistoryError::Io { path, source }),
    }
}

pub fn save(root: &Path, history: &History) -> Result<(), HistoryError> {
    let path = location(root);
    let bytes = postcard::to_stdvec(history)?;
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, bytes))
        .map_err(|source| HistoryError::Io { path, source })
}

fn location(root: &Path) -> PathBuf {
    root.join(STATE_DIR).join(HISTORY_FILE)
}
