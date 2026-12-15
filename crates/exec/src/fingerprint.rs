use std::{
    fs::{self, File},
    hash::{self, Hash as _},
    io::{self, ErrorKind, Write},
    path::{Component, Path, PathBuf},
};

use blake3::{Hash, Hasher};
use glob::Pattern;
use parking_lot::Mutex;
use raddle_copy::CopyError;
use raddle_deps::{File as Root, Session};
use raddle_model::{Action, Build, FileSource, Language, Projects, PublishingAction, STATE_DIR, TaskSpec};
use walkdir::WalkDir;

use super::{
    ActionError, Outcome,
    history::{Entry, FileHash, Files, Fingerprint, Record, Snapshot},
    job::Execution,
};

pub fn record(
    (dir, spec): (&Path, &TaskSpec),
    snapshot: Snapshot,
    outcome: Outcome,
    files: &Mutex<Files>,
) -> Result<Execution, ActionError> {
    Ok(Execution {
        outcome,
        entry: Entry::Stored(snapshot.record(outputs(dir, spec, files)?)),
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
    cache: &Mutex<Files>,
) -> Result<(Snapshot, Hash), ActionError> {
    let mut actions = Hasher::new();
    action.hash(&mut Feed(&mut actions));
    tests.iter().for_each(|pattern| word(&mut actions, pattern));
    if let Action::Publishing(PublishingAction::GenerateMavenPom(publication, _)) = action {
        raddle_publish::pom(build, *publication)?.hash(&mut Feed(&mut actions));
    }
    main_class.hash(&mut Feed(&mut actions));
    let actions = actions.finalize();
    let inputs = fingerprints(roots((build, session), dir, spec.inputs())?, cache)?;
    let sources = fingerprints(roots((build, session), dir, spec.sources())?, cache)?;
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
    hasher.update(&digest(javac, cache)?);
    write!(hasher, "{language:?}").map_err(|source| unreadable(javac.to_path_buf(), source))?;
    fingerprints(roots(context, dir, processors)?, cache)?
        .iter()
        .for_each(|(file, hash)| {
            word(&mut hasher, &file.to_string_lossy());
            hasher.update(hash);
        });
    Ok(hasher.finalize())
}

pub fn digest(file: &Path, cache: &Mutex<Files>) -> Result<[u8; 32], ActionError> {
    snapshot(file, cache).map_err(|source| unreadable(file.to_path_buf(), source))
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

fn fingerprints<'a>(
    roots: impl IntoIterator<Item = Root<'a>>,
    cache: &Mutex<Files>,
) -> Result<Vec<Fingerprint>, ActionError> {
    files(roots)?
        .into_iter()
        .map(|file| match snapshot(&file, cache) {
            Ok(hash) => Ok((file, hash)),
            Err(source) => Err(unreadable(file, source)),
        })
        .collect()
}

fn snapshot(file: &Path, cache: &Mutex<Files>) -> io::Result<[u8; 32]> {
    let metadata = fs::metadata(file)?;
    let (len, modified) = (metadata.len(), metadata.modified()?);
    let cached = cache.lock().get(file).copied();
    if let Some(cached) = cached.filter(|cached| cached.len == len && cached.modified == modified) {
        return Ok(cached.hash);
    }
    let hash = *Hasher::new().update_reader(File::open(file)?)?.finalize().as_bytes();
    cache
        .lock()
        .insert(file.to_path_buf(), FileHash { len, modified, hash });
    Ok(hash)
}

pub fn files<'a>(roots: impl IntoIterator<Item = Root<'a>>) -> Result<Vec<PathBuf>, ActionError> {
    let mut base: Option<(&Path, String)> = None;
    let mut files = roots.into_iter().try_fold(Vec::new(), |mut files, root| {
        let (dir, pattern) = match root {
            Root::Pattern(dir, pattern) => (dir, pattern),
            Root::Path(path) => {
                if path.is_file() {
                    files.push(path);
                }
                return Ok::<_, ActionError>(files);
            }
        };
        if base.as_ref().is_none_or(|(last, _)| *last != dir) {
            base = Some((dir, Pattern::escape(&dir.to_string_lossy())));
        }
        let base = base.as_ref().map_or_default(|(_, escaped)| escaped.as_str());
        let escaped = Pattern::escape(pattern.as_ref());
        let literal = pattern.is_path();
        let text = if pattern.is_literal() {
            &escaped
        } else {
            pattern.as_ref()
        };
        glob::glob(&format!("{base}/{text}"))
            .map_err(|error| unreadable(dir.to_path_buf(), io::Error::new(ErrorKind::InvalidInput, error)))?
            .try_for_each(|found| {
                let found = found.map_err(|error| unreadable(error.path().to_path_buf(), error.into()))?;
                collect(dir, found, literal, &mut files)
            })?;
        Ok(files)
    })?;
    files.sort_unstable();
    files.dedup();
    Ok(files)
}

fn collect(dir: &Path, found: PathBuf, literal: bool, files: &mut Vec<PathBuf>) -> Result<(), ActionError> {
    if !(literal && found.is_dir()) {
        if found.is_file() && is_tracked(dir, &found) {
            files.push(found);
        }
        return Ok(());
    }
    WalkDir::new(&found).into_iter().try_for_each(|entry| {
        let entry = entry.map_err(|error| {
            let path = error.path().unwrap_or(&found).to_path_buf();
            unreadable(path, error.into())
        })?;
        if entry.file_type().is_file() && is_tracked(dir, entry.path()) {
            files.push(entry.into_path());
        }
        Ok(())
    })
}

fn is_tracked(dir: &Path, path: &Path) -> bool {
    path.strip_prefix(dir).map_or(true, |relative| {
        relative.components().next() != Some(Component::Normal(STATE_DIR.as_ref()))
    })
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
