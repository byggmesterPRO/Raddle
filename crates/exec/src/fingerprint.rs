use std::{
    fs::{self, File},
    hash::{self, Hash as _},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

use blake3::{Hash, Hasher};
use parking_lot::Mutex;
use raddle_copy::CopyError;
use raddle_deps::{File as Root, Session};
use raddle_model::{Action, Build, FileSource, Language, Projects, PublishingAction, TaskSpec};
use raddle_walk::{Listed, Stamp};

use super::{
    ActionError, Outcome,
    history::{Entry, FileHash, Files, Fingerprint, Record, Snapshot},
    job::{Execution, Shared},
};

pub fn record(
    (dir, spec): (&Path, &TaskSpec),
    snapshot: Snapshot,
    outcome: Outcome,
    shared: Shared<'_, '_>,
) -> Result<Execution, ActionError> {
    let outputs = outputs(dir, spec, shared.files)?;
    if let Some(reads) = shared.reads {
        let (mut reads, files) = (reads.lock(), shared.files.lock());
        outputs
            .iter()
            .filter_map(|(output, _)| files.get(output).map(|known| (output, known.stamp)))
            .for_each(|(output, stamp)| reads.wrote(output, stamp));
    }
    Ok(Execution {
        outcome,
        entry: Entry::Stored(snapshot.record(outputs)),
    })
}

pub fn roots<'a>(
    (build, session): (&'a Build, &Session),
    dir: &'a Path,
    sources: impl IntoIterator<Item = &'a FileSource>,
) -> Result<Vec<Root<'a>>, ActionError> {
    sources.into_iter().try_fold(Vec::new(), |mut roots, source| {
        match source {
            FileSource::Pattern(pattern) => roots.push(Root::Pattern(dir, pattern)),
            FileSource::Outputs(task) => {
                let tasks = build.tasks();
                let dir = build.projects().dir(tasks.project(*task));
                roots.extend(tasks.spec(*task).outputs().map(|pattern| Root::Pattern(dir, pattern)));
            }
            FileSource::Configuration(configuration, excluded) => {
                let excluded = excluded.map(|excluded| raddle_deps::files_in(build, excluded, session));
                let excluded = excluded.transpose()?.unwrap_or_default();
                let files = raddle_deps::files_in(build, *configuration, session)?.into_iter();
                roots.extend(files.filter(|file| !excluded.contains(file)));
            }
        }
        Ok(roots)
    })
}

pub fn inputs(
    (build, session): (&Build, &Session),
    (dir, main_class): (&Path, Option<&str>),
    (spec, action, tests): (&TaskSpec, &Action, &[&str]),
    shared: Shared<'_, '_>,
) -> Result<(Snapshot, Hash), ActionError> {
    let mut actions = Hasher::new();
    action.hash(&mut Feed(&mut actions));
    tests.iter().for_each(|pattern| word(&mut actions, pattern));
    if let Action::Publishing(PublishingAction::GenerateMavenPom(publication, _)) = action {
        raddle_publish::pom(build, *publication)?.hash(&mut Feed(&mut actions));
    }
    main_class.hash(&mut Feed(&mut actions));
    let actions = actions.finalize();
    let inputs = read(roots((build, session), dir, spec.inputs())?, shared)?;
    let sources = read(roots((build, session), dir, spec.sources())?, shared)?;
    let mut key = Hasher::new();
    key.update(actions.as_bytes())
        .update(&u64::try_from(spec.outputs().count()).unwrap_or(u64::MAX).to_le_bytes());
    spec.outputs().for_each(|pattern| word(&mut key, pattern.as_ref()));
    let base = build.projects().dir(Projects::ROOT);
    inputs.iter().chain(&sources).for_each(|(file, hash)| {
        word(&mut key, &file.strip_prefix(base).unwrap_or(file).to_string_lossy());
        key.update(hash);
    });
    Ok((Snapshot::new(*actions.as_bytes(), inputs, sources), key.finalize()))
}

pub fn configuration(
    context: (&Build, &Session),
    dir: &Path,
    (action, processors): (&Action, &[FileSource]),
    (javac, language): (&Path, Language),
    cache: &Mutex<Files>,
) -> Result<Hash, ActionError> {
    let mut hasher = Hasher::new();
    action.hash(&mut Feed(&mut hasher));
    word(&mut hasher, &javac.to_string_lossy());
    let stamp = fs::metadata(javac).and_then(|metadata| Stamp::of(&metadata));
    hasher.update(&digest(
        (javac, stamp.map_err(|source| unreadable(javac.to_path_buf(), source))?),
        cache,
    )?);
    write!(hasher, "{language:?}").map_err(|source| unreadable(javac.to_path_buf(), source))?;
    fingerprints(roots(context, dir, processors)?, cache)?
        .iter()
        .for_each(|(file, hash)| {
            word(&mut hasher, &file.to_string_lossy());
            hasher.update(hash);
        });
    Ok(hasher.finalize())
}

/// The hash of a listed file: the cached one while its stamp still matches, else read and cached anew.
pub fn digest((file, stamp): (&Path, Stamp), cache: &Mutex<Files>) -> Result<[u8; 32], ActionError> {
    let cached = cache.lock().get(file).copied();
    if let Some(cached) = cached.filter(|cached| cached.stamp == stamp) {
        return Ok(cached.hash);
    }
    let read = File::open(file).and_then(|reader| {
        Hasher::new()
            .update_reader(reader)
            .map(|hasher| *hasher.finalize().as_bytes())
    });
    let hash = read.map_err(|source| unreadable(file.to_path_buf(), source))?;
    known(cache, file, stamp, hash);
    Ok(hash)
}

/// Records a hash taken from bytes already read, so a later snapshot of the same file reads nothing.
pub fn known(cache: &Mutex<Files>, file: &Path, stamp: Stamp, hash: [u8; 32]) {
    cache.lock().insert(file.to_path_buf(), FileHash { stamp, hash });
}

pub fn produced(outputs: &[Fingerprint]) -> [u8; 32] {
    let mut hasher = Hasher::new();
    outputs.iter().for_each(|(file, hash)| {
        word(&mut hasher, &file.to_string_lossy());
        hasher.update(hash);
    });
    *hasher.finalize().as_bytes()
}

pub fn is_empty<'a>(roots: impl IntoIterator<Item = Root<'a>>) -> Result<bool, ActionError> {
    Ok(files(roots)?.is_empty())
}

pub fn clean(dir: &Path, previous: Option<&Record>) -> Result<bool, ActionError> {
    let produced = previous.into_iter().flat_map(Record::produced);
    produced
        .filter(|path| path.starts_with(dir))
        .try_fold(false, |cleaned, path| Ok(remove(dir, path)? || cleaned))
}

pub fn remove(dir: &Path, path: &Path) -> Result<bool, ActionError> {
    match fs::remove_file(path) {
        Ok(()) => {
            prune(dir, path);
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(source) => Err(ActionError::Delete {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn prune(dir: &Path, path: &Path) {
    path.ancestors()
        .skip(1)
        .take_while(|parent| *parent != dir && parent.starts_with(dir))
        .all(|parent| fs::remove_dir(parent).is_ok());
}

pub fn outputs(dir: &Path, spec: &TaskSpec, cache: &Mutex<Files>) -> Result<Vec<Fingerprint>, ActionError> {
    fingerprints(spec.outputs().map(|pattern| Root::Pattern(dir, pattern)), cache)
}

/// The fingerprints of what a task reads, which are its inputs as of now.
fn read(roots: Vec<Root<'_>>, shared: Shared<'_, '_>) -> Result<Vec<Fingerprint>, ActionError> {
    let found = listed(roots)?;
    if let Some(reads) = shared.reads {
        let mut reads = reads.lock();
        found.iter().for_each(|(file, stamp)| reads.read(file, *stamp));
    }
    hashed(found, shared.files)
}

fn fingerprints<'a>(
    roots: impl IntoIterator<Item = Root<'a>>,
    cache: &Mutex<Files>,
) -> Result<Vec<Fingerprint>, ActionError> {
    hashed(listed(roots)?, cache)
}

fn hashed(found: Vec<Listed>, cache: &Mutex<Files>) -> Result<Vec<Fingerprint>, ActionError> {
    found
        .into_iter()
        .map(|(file, stamp)| digest((&file, stamp), cache).map(|hash| (file, hash)))
        .collect()
}

pub fn files<'a>(roots: impl IntoIterator<Item = Root<'a>>) -> Result<Vec<PathBuf>, ActionError> {
    Ok(listed(roots)?.into_iter().map(|(file, _)| file).collect())
}

/// The files the roots name, each once and in path order, with the stamps their listings reported.
pub fn listed<'a>(roots: impl IntoIterator<Item = Root<'a>>) -> Result<Vec<Listed>, ActionError> {
    let mut found = Vec::new();
    roots.into_iter().try_for_each(|root| match root {
        Root::Pattern(dir, pattern) => {
            raddle_walk::files(dir, pattern, &mut found).map_err(|(path, source)| unreadable(path, source))
        }
        Root::Path(path) => match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => match Stamp::of(&metadata) {
                Ok(stamp) => {
                    found.push((path, stamp));
                    Ok(())
                }
                Err(source) => Err(unreadable(path, source)),
            },
            _ => Ok(()),
        },
    })?;
    found.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    found.dedup_by(|(left, _), (right, _)| left == right);
    Ok(found)
}

const fn unreadable(path: PathBuf, source: io::Error) -> ActionError {
    ActionError::Copy(CopyError::Read { path, source })
}

struct Feed<'h>(&'h mut Hasher);

impl hash::Hasher for Feed<'_> {
    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn finish(&self) -> u64 {
        self.0
            .finalize()
            .as_bytes()
            .first_chunk()
            .copied()
            .map_or(0, u64::from_le_bytes)
    }
}

fn word(hasher: &mut Hasher, text: &str) {
    hasher
        .update(&u64::try_from(text.len()).unwrap_or(u64::MAX).to_le_bytes())
        .update(text.as_bytes());
}
