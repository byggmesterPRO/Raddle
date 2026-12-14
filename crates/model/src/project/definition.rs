use std::{collections::btree_map::Entry, iter, path::PathBuf};

use super::{BUILD_SRC, Include, IncludedBuildError, LoadError, LoadErrorKind, Located, Path, identity};

#[derive(Debug)]
pub struct Definition {
    build: Path,
    dir: PathBuf,
    name: String,
    include: Vec<Include>,
}

impl Definition {
    pub(crate) const fn new(build: Path, dir: PathBuf, name: String, include: Vec<Include>) -> Self {
        Self {
            build,
            dir,
            name,
            include,
        }
    }

    pub(super) fn locate(self, located: &mut Located) -> Result<(Path, String), LoadError> {
        let Self {
            build,
            dir: root,
            name,
            include,
        } = self;
        let local = include
            .into_iter()
            .flat_map(|path| iter::successors(Some(Path::from(path)), Path::parent))
            .filter(|path| *path != Path::ROOT);
        for path in local {
            if path.depth() == 1 && path.name() == Some(BUILD_SRC) {
                return Err(LoadErrorKind::ReservedName.into());
            }
            let dir = path.segments().fold(root.to_path_buf(), |dir, segment| dir.join(segment));
            let path = identity(&build, path);
            located.entry((path.depth(), path)).or_insert(dir);
        }
        match located.entry((build.depth(), identity(&build, Path::ROOT))) {
            Entry::Occupied(_) if build != Path::ROOT => {
                let build = build.name().unwrap_or_default().to_owned();
                Err(IncludedBuildError::ProjectName { dir: root, name: build }.into())
            }
            entry => {
                entry.or_insert(root);
                Ok((build, name))
            }
        }
    }
}
