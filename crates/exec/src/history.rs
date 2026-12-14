use std::{
    borrow::Cow,
    fmt, fs,
    io::ErrorKind,
    iter,
    path::{Path, PathBuf},
    time::SystemTime,
};

use derive_more::Display;
use itertools::{EitherOrBoth, Itertools};
use raddle_model::{Path as TaskPath, STATE_DIR};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use super::{
    HistoryError,
    config::{HISTORY_FILE, MAX_OUT_OF_DATE_MESSAGES},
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
    ) -> Option<Changes<'s>> {
        if previous.failed {
            return Some(Changes::from(Change::Failed));
        }
        if previous.actions != self.actions {
            return Some(Changes::from(Change::Actions(task)));
        }
        let mut found = Slots::default();
        let output = |(path, kind): (&'s Path, Kind)| (Change::Output(path, kind), kind == Kind::Added);
        found.gather(diff(&previous.outputs, outputs).map(output));
        if found.is_empty() {
            let properties = [
                (Property::Inputs, &previous.inputs, &self.inputs),
                (Property::Sources, &previous.sources, &self.sources),
            ];
            properties.into_iter().for_each(|(property, previous, current)| {
                let input =
                    |(path, kind): (&'s Path, Kind)| (Change::Input(property, path, kind), kind == Kind::Removed);
                found.gather(diff(previous, current).map(input));
            });
        }
        found.into_changes()
    }

    pub fn incremental(&self, previous: &Record, outputs: &[Fingerprint]) -> bool {
        !previous.failed && previous.actions == self.actions && previous.outputs == outputs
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
    Untracked(&'static str),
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
            Self::Untracked(reason) => write!(f, "Task is untracked because: {reason}"),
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

#[derive(Debug, Clone, Copy)]
pub struct Changes<'s> {
    first: Change<'s>,
    rest: [Option<Change<'s>>; MAX_OUT_OF_DATE_MESSAGES],
}

impl<'s> From<Change<'s>> for Changes<'s> {
    fn from(first: Change<'s>) -> Self {
        Self {
            first,
            rest: [None; MAX_OUT_OF_DATE_MESSAGES],
        }
    }
}

impl fmt::Display for Changes<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [shown @ .., more] = self.rest;
        iter::once(self.first)
            .chain(shown.into_iter().flatten())
            .try_for_each(|change| write!(f, "\n  {change}"))?;
        more.map_or(Ok(()), |_| f.write_str("\n  and more..."))
    }
}

#[derive(Default)]
struct Slots<'s>([Option<Change<'s>>; MAX_OUT_OF_DATE_MESSAGES + 1]);

impl<'s> Slots<'s> {
    fn push(&mut self, change: Change<'s>) {
        if let Some(slot) = self.0.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(change);
        }
    }

    fn gather(&mut self, changes: impl Iterator<Item = (Change<'s>, bool)>) {
        let mut later = Self::default();
        changes.for_each(|(change, deferred)| {
            if deferred {
                later.push(change);
            } else {
                self.push(change);
            }
        });
        later.0.into_iter().flatten().for_each(|change| self.push(change));
    }

    const fn is_empty(&self) -> bool {
        self.0[0].is_none()
    }

    fn into_changes(self) -> Option<Changes<'s>> {
        let [first, rest @ ..] = self.0;
        first.map(|first| Changes { first, rest })
    }
}

fn diff<'s>(previous: &'s [Fingerprint], current: &'s [Fingerprint]) -> impl Iterator<Item = (&'s Path, Kind)> {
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use raddle_model::Path as TaskPath;

    use super::{Fingerprint, Record, Snapshot};

    #[test]
    fn changes_follow_gradles_order_and_limit() {
        let task = TaskPath::parse(":x").expect("task path parses");
        let file = |name: &str, hash: u8| (PathBuf::from(name), [hash; 32]);
        let files = |names: &[(&str, u8)]| {
            names
                .iter()
                .map(|&(name, hash)| file(name, hash))
                .collect::<Vec<Fingerprint>>()
        };
        let snapshot = |inputs: &[(&str, u8)]| Snapshot::new([0; 32], files(inputs), Vec::new());
        let previous = snapshot(&[("a", 0), ("b", 0), ("c", 0)]).record(files(&[("o", 0), ("p", 0)]));
        let shown = |current: &Snapshot, outputs: &[Fingerprint], previous: &Record| {
            current
                .changes(&task, previous, outputs)
                .map_or_else(String::new, |changes| changes.to_string())
        };
        let outputs = files(&[("n", 0), ("p", 1)]);
        let unchanged = files(&[("o", 0), ("p", 0)]);
        let inputs = snapshot(&[("a", 1), ("c", 0), ("d", 0), ("e", 0)]);
        assert_eq!(
            [
                shown(&inputs, &outputs, &previous),
                shown(&inputs, &unchanged, &previous),
                shown(&snapshot(&[("a", 0), ("b", 0), ("c", 0)]), &unchanged, &previous),
            ],
            [
                "\n  Output property 'outputs' file o has been removed.\n  \
                 Output property 'outputs' file p has changed.\n  \
                 Output property 'outputs' file n has been added.",
                "\n  Input property 'inputs' file a has changed.\n  \
                 Input property 'inputs' file d has been added.\n  \
                 Input property 'inputs' file e has been added.\n  and more...",
                "",
            ]
        );
    }
}
