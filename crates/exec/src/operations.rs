use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use raddle_copy::{Kind, Spec};
use raddle_deps::{File as Root, Session};
use raddle_model::{Build, FilePattern, FileSource};

use super::{ActionError, fingerprint};

pub fn delete<'a>(dir: &Path, patterns: impl IntoIterator<Item = &'a FilePattern>) -> Result<bool, ActionError> {
    patterns.into_iter().try_fold(false, |deleted, pattern| {
        if !pattern.is_path() {
            return fingerprint::files([Root::Pattern(dir, pattern)])?
                .into_iter()
                .try_fold(deleted, |_, path| remove(path, false));
        }
        let path = dir.join(pattern.as_ref());
        match fs::symlink_metadata(&path) {
            Ok(metadata) => remove(path, metadata.is_dir()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(deleted),
            Err(source) => Err(ActionError::Remove {
                path,
                directory: false,
                source,
            }),
        }
    })
}

fn remove(path: PathBuf, directory: bool) -> Result<bool, ActionError> {
    let removed = if directory {
        fs::remove_dir_all(&path)
    } else {
        fs::remove_file(&path)
    };
    removed.map(|()| true).map_err(|source| ActionError::Remove {
        path,
        directory,
        source,
    })
}

pub fn copy(
    context: (&Build, &Session),
    dir: &Path,
    (from, specs): (&[FileSource], &[Spec]),
    (into, kind): (&FilePattern, &Kind),
) -> Result<bool, ActionError> {
    let specs = raddle_copy::sources(specs, from)
        .map(|(spec, from)| Ok::<_, ActionError>((spec, expand(fingerprint::roots(context, dir, from)?)?)));
    raddle_copy::copy(kind, &dir.join(into.as_ref()), specs)
}

pub fn expand(roots: Vec<Root<'_>>) -> Result<Vec<PathBuf>, ActionError> {
    roots.into_iter().try_fold(Vec::new(), |mut paths, root| {
        match root {
            Root::Path(path) => paths.push(path),
            Root::Pattern(dir, pattern) if pattern.is_path() => paths.push(dir.join(pattern.as_ref())),
            root @ Root::Pattern(..) => paths.extend(fingerprint::files([root])?),
        }
        Ok(paths)
    })
}
