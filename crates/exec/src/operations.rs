use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use raddle_copy::CopyError;
use raddle_deps::{File as Root, Session};
use raddle_model::{Action, Build, Copied, FilePattern, Work};

use super::{ActionError, fingerprint};

pub fn delete<'a>(dir: &Path, patterns: impl IntoIterator<Item = &'a FilePattern>) -> Result<bool, ActionError> {
    patterns.into_iter().try_fold(false, |deleted, pattern| {
        if !pattern.is_path() {
            return fingerprint::files([Root::Pattern(dir, pattern)])?
                .into_iter()
                .try_fold(deleted, |_, path| removed(&path, false));
        }
        let path = dir.join(pattern.as_ref());
        match fs::symlink_metadata(&path) {
            Ok(metadata) => removed(&path, metadata.is_dir()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(deleted),
            Err(source) => Err(CopyError::Remove {
                path,
                directory: false,
                source,
            }
            .into()),
        }
    })
}

fn removed(path: &Path, directory: bool) -> Result<bool, ActionError> {
    raddle_copy::remove(path, directory)
        .map(|()| true)
        .map_err(ActionError::from)
}

pub fn copy(context: (&Build, &Session), dir: &Path, copied: &Copied) -> Result<bool, ActionError> {
    let Copied {
        contents,
        into,
        kind,
        installation,
        descriptor,
        ..
    } = copied;
    let destination = dir.join(into.as_ref());
    let installed = installation.and_then(|task| {
        let Work::Action(Action::CreateStartScripts(start)) = context.0.tasks().spec(task).work() else {
            return None;
        };
        Some((start.application_name.as_str(), start.executable_dir.as_str()))
    });
    if let Some((application, executable_dir)) = installed {
        raddle_copy::guard(&destination, application, executable_dir)?;
    }
    let specs = contents
        .specs()
        .map(|(spec, from)| Ok::<_, ActionError>((spec, expand(fingerprint::roots(context, dir, from)?)?)));
    raddle_copy::copy((*kind, descriptor.as_ref()), &destination, specs)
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
