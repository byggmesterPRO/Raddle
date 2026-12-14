use std::{collections::btree_map::Entry, iter, path::Path as FsPath};

use derive_more::Into;
use serde::Deserialize;
use thiserror::Error;

use super::{
    LoadError, LoadErrorKind, Located, NameError, Path, Settings,
    config::{BUILD_SRC, INCLUDE_HINT, SEPARATOR},
    identity,
    name::{Noun, Project, validate},
};

#[derive(Debug, Error)]
#[error("{0} {INCLUDE_HINT}")]
pub struct IncludeError(NameError);

#[derive(Debug, Deserialize, Into)]
#[serde(try_from = "String")]
pub struct Include(Path);

impl TryFrom<String> for Include {
    type Error = IncludeError;

    fn try_from(text: String) -> Result<Self, IncludeError> {
        let text = text
            .strip_prefix(SEPARATOR)
            .unwrap_or(&text)
            .trim_end_matches(SEPARATOR);
        if text.is_empty() {
            return Ok(Self(Path::ROOT));
        }
        text.split(SEPARATOR)
            .try_fold(Path::ROOT, |path, segment| {
                validate(segment, Project::DESCRIPTION).map(|()| path.child(segment))
            })
            .map(Self)
            .map_err(IncludeError)
    }
}

pub(super) fn locate(settings: Settings, located: &mut Located) -> Result<(Path, String), LoadError> {
    let (build, root, name, include) = settings;
    let local = include
        .into_iter()
        .flat_map(|path| iter::successors(Some(Path::from(path)), Path::parent))
        .filter(|path| *path != Path::ROOT);
    for path in local {
        if path.depth() == 1 && path.name() == Some(BUILD_SRC) {
            return Err(LoadErrorKind::ReservedName.into());
        }
        let dir = iter::once(root.as_path())
            .chain(path.segments().map(FsPath::new))
            .collect();
        let path = identity(&build, path);
        located.entry((path.depth(), path)).or_insert(dir);
    }
    match located.entry((build.depth(), identity(&build, Path::ROOT))) {
        Entry::Occupied(_) if build != Path::ROOT => {
            let (dir, name) = (root.display().to_string(), build.name().unwrap_or_default().to_owned());
            Err(NameError::ProjectName { dir, name }.into())
        }
        entry => {
            entry.or_insert(root);
            Ok((build, name))
        }
    }
}
