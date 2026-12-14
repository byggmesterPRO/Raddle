#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use walkdir::WalkDir;

use super::{
    CopyError, Permissions, Spec,
    config::LIB_DIRECTORY,
    walk::{Node, visit},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    application: String,
    executable_dir: String,
}

impl Installation {
    #[must_use]
    pub const fn new(application: String, executable_dir: String) -> Self {
        Self {
            application,
            executable_dir,
        }
    }

    fn check(&self, destination: &Path) -> Result<(), CopyError> {
        if !destination.is_dir() {
            return Ok(());
        }
        let mut children = fs::read_dir(destination).map_err(|source| CopyError::List {
            path: destination.to_path_buf(),
            source,
        })?;
        let installed = [LIB_DIRECTORY, self.executable_dir.as_str()]
            .iter()
            .all(|child| destination.join(child).is_dir());
        if children.next().is_none() || installed {
            return Ok(());
        }
        Err(CopyError::Overwrite {
            destination: destination.to_path_buf(),
            application: self.application.to_owned(),
        })
    }
}

pub fn copy<'s, E: From<CopyError>>(
    destination: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
) -> Result<bool, E> {
    visit(specs, |relative, node| place(destination, relative, node).map_err(E::from)).map(|seen| !seen.is_empty())
}

pub fn sync<'s, E: From<CopyError>>(
    destination: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
    installation: Option<&Installation>,
) -> Result<bool, E> {
    if let Some(installation) = installation {
        installation.check(destination)?;
    }
    let seen = visit(specs, |relative, node| place(destination, relative, node).map_err(E::from))?;
    if !destination.is_dir() {
        return Ok(!seen.is_empty());
    }
    let deleted = WalkDir::new(destination)
        .min_depth(1)
        .contents_first(true)
        .into_iter()
        .try_fold(false, |deleted, entry| {
            let entry = entry.map_err(|error| CopyError::Read {
                path: error.path().unwrap_or(destination).to_path_buf(),
                source: error.into(),
            })?;
            let kept = entry
                .path()
                .strip_prefix(destination)
                .is_ok_and(|relative| seen.contains(relative));
            if kept {
                return Ok(deleted);
            }
            remove(entry.path(), entry.file_type().is_dir()).map(|()| true)
        })?;
    Ok(!seen.is_empty() || deleted)
}

fn place(destination: &Path, relative: &Path, node: Node<'_>) -> Result<(), CopyError> {
    let target = destination.join(relative);
    let placed = match node {
        Node::Directory(permissions) => fs::create_dir_all(&target).and_then(|()| chmod(&target, permissions)),
        Node::File(source, permissions) => target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::copy(source, &target))
            .and_then(|_| chmod(&target, permissions)),
    };
    placed.map_err(|source| CopyError::Copy {
        from: node.origin(relative).to_path_buf(),
        to: target,
        source,
    })
}

fn remove(path: &Path, directory: bool) -> Result<(), CopyError> {
    let removed = if directory {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    removed.map_err(|source| CopyError::Remove {
        path: path.to_path_buf(),
        directory,
        source,
    })
}

#[cfg(unix)]
fn chmod(target: &Path, permissions: Option<Permissions>) -> io::Result<()> {
    permissions.map_or(Ok(()), |permissions| {
        fs::set_permissions(target, fs::Permissions::from_mode(permissions.mode()))
    })
}

#[cfg(not(unix))]
fn chmod(_: &Path, _: Option<Permissions>) -> io::Result<()> {
    Ok(())
}
