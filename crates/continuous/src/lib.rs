mod changes;
mod config;
mod inputs;

use std::{
    convert::Infallible,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use crossbeam_channel::{Receiver, after, never, select, unbounded};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use raddle_exec::Reads;
use raddle_model::{Build, Projects};
use raddle_walk::Stamp;
use thiserror::Error;

use changes::Change;
pub use changes::Changes;
use config::KINDS;
use inputs::{Inputs, joined};

/// Why a continuous build ends by itself.
#[derive(Debug, Error)]
pub enum Exit {
    #[error("Exiting continuous build as Raddle did not detect any file system inputs.")]
    NoInputs,
    #[error("Exiting continuous build as Raddle cannot watch '{}': {source}", dir.display())]
    Unwatched { dir: PathBuf, source: notify::Error },
}

/// A build that may be running, while events on the files of its projects are collected.
pub struct Watching<'b> {
    _watcher: RecommendedWatcher,
    events: Receiver<notify::Result<Event>>,
    quiet: Duration,
    /// Each project directory behind the path its events come with: links resolved, and in the case on disk.
    places: Vec<(PathBuf, &'b Path)>,
}

/// A build that has run, and what its tasks read.
pub struct Waiting<'b> {
    watching: Watching<'b>,
    inputs: Inputs<'b>,
    reads: Reads,
}

impl<'b> Watching<'b> {
    /// Watches the directories of every project. A change ends the wait once nothing else changed for `quiet`.
    ///
    /// # Errors
    /// When a project directory cannot be watched.
    pub fn start(build: &'b Build, quiet: Duration) -> Result<Self, Exit> {
        let unwatched = |dir: &Path, source| Exit::Unwatched {
            dir: dir.to_path_buf(),
            source,
        };
        let (sender, events) = unbounded();
        let config = Config::default().with_event_kinds(KINDS).with_follow_symlinks(false);
        let projects = build.projects();
        let mut watcher = RecommendedWatcher::new(sender, config)
            .map_err(|source| unwatched(projects.dir(Projects::ROOT), source))?;
        let places = projects
            .ids()
            .map(|project| projects.dir(project))
            .filter_map(|dir| dunce::canonicalize(dir).ok().map(|place| (place, dir)))
            .collect::<Vec<_>>();
        places
            .iter()
            .enumerate()
            .filter(|&(index, (place, _))| !places[..index].iter().any(|(outer, _)| place.starts_with(outer)))
            .try_for_each(|(_, (place, dir))| {
                watcher
                    .watch(place, RecursiveMode::Recursive)
                    .map_err(|source| unwatched(dir, source))
            })?;
        // before the build, only the directories that may not be entered: those change nothing
        events.try_iter().for_each(drop);
        Ok(Self {
            _watcher: watcher,
            events,
            quiet,
            places,
        })
    }

    /// Takes the inputs of the tasks that started as what to wait for.
    ///
    /// # Errors
    /// When the tasks read no files.
    pub fn ran(self, build: &'b Build, reads: Reads) -> Result<Waiting<'b>, Exit> {
        let inputs = Inputs::new(build, reads.tasks(), |place| self.spelled(place)).ok_or(Exit::NoInputs)?;
        Ok(Waiting {
            watching: self,
            inputs,
            reads,
        })
    }

    /// The path as it is in the innermost project directory around it.
    fn spelled(&self, path: &Path) -> Option<PathBuf> {
        self.places
            .iter()
            .filter_map(|(place, dir)| path.strip_prefix(place).ok().map(|relative| (relative, dir)))
            .min_by_key(|(relative, _)| relative.as_os_str().len())
            .map(|(relative, dir)| joined(dir, relative))
    }
}

impl Waiting<'_> {
    /// Waits until an input is not as the build read it, which it may already be; `None` once `cancelled`
    /// disconnects. An event is only a reason to look: the build itself causes most of them.
    #[must_use]
    pub fn changed(self, cancelled: &Receiver<Infallible>) -> Option<Changes> {
        let quiet = self.watching.quiet;
        let mut changes = Changes::default();
        let (mut settled, mut overflown) = (never(), None);
        loop {
            select! {
                recv(self.watching.events) -> event => match event {
                    Ok(Ok(event)) if event.need_rescan() => {
                        overflown.get_or_insert_with(|| after(quiet));
                    }
                    Ok(Ok(event)) => {
                        if self.look(&event, &mut changes) {
                            settled = after(quiet);
                        }
                    }
                    Ok(Err(_)) | Err(_) => return Some(changes.failed()),
                },
                recv(overflown.as_ref().unwrap_or(&never())) -> _ => {
                    overflown = None;
                    if self.watching.places.iter().fold(false, |any, (_, dir)| self.compare(dir, &mut changes) | any) {
                        settled = after(quiet);
                    }
                }
                recv(settled) -> _ => return Some(changes),
                recv(cancelled) -> _ => return None,
            }
        }
    }

    /// Looks at the paths of an event. A directory is modified with every file in it, which have their own events.
    fn look(&self, event: &Event, changes: &mut Changes) -> bool {
        let content = matches!(event.kind, EventKind::Modify(kind) if !matches!(kind, ModifyKind::Name(_)));
        event
            .paths
            .iter()
            .flat_map(|path| {
                self.watching
                    .spelled(path)
                    .into_iter()
                    .chain(self.inputs.spellings(path))
            })
            .fold(false, |any, path| {
                let changed = match fs::metadata(&path) {
                    Ok(metadata) if metadata.is_dir() => !content && self.compare(&path, changes),
                    Ok(metadata) => self.check(path, Stamp::of(&metadata).ok(), changes),
                    Err(_) => self.gone(&path, changes),
                };
                changed | any
            })
    }

    /// Compares every file below a directory with what the build read.
    fn compare(&self, dir: &Path, changes: &mut Changes) -> bool {
        let mut found = Vec::new();
        raddle_walk::below(dir, &mut found).unwrap_or_else(drop);
        let listed = found
            .into_iter()
            .fold(false, |any, (file, stamp)| self.check(file, Some(stamp), changes) | any);
        self.gone(dir, changes) | listed
    }

    /// Adds the files the build read that are gone from a path, which was one or a directory of them.
    fn gone(&self, path: &Path, changes: &mut Changes) -> bool {
        self.reads
            .below(path)
            .filter(|file| !file.exists())
            .fold(false, |any, file| self.check(file.to_path_buf(), None, changes) | any)
    }

    /// Adds a file as a change when it is an input and its stamp `now` is not the one the build read it with.
    fn check(&self, file: PathBuf, now: Option<Stamp>, changes: &mut Changes) -> bool {
        let change = match (self.reads.stamp(&file), now) {
            (None, Some(_)) if self.inputs.name(&file) => Change::New,
            (Some(_), None) => Change::Deleted,
            (Some(read), Some(now)) if read != now => Change::Modified,
            _ => return false,
        };
        changes.add(file, change);
        true
    }
}
