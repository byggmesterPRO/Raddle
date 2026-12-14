use std::path::{Path, PathBuf};

use itertools::Itertools;
use rustc_hash::FxHashSet;
use walkdir::{DirEntry, WalkDir};

use super::{CopyError, Permissions, Spec, config::ENTRY_SEPARATOR};

#[derive(Debug, Clone, Copy)]
pub enum Node<'a> {
    Directory(Option<Permissions>),
    File(&'a Path, Option<Permissions>),
}

impl<'a> Node<'a> {
    pub const fn origin<'p>(self, relative: &'p Path) -> &'p Path
    where
        'a: 'p,
    {
        match self {
            Self::Directory(_) => relative,
            Self::File(source, _) => source,
        }
    }
}

pub fn visit<'s, E: From<CopyError>>(
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
    mut apply: impl FnMut(&Path, Node<'_>) -> Result<(), E>,
) -> Result<FxHashSet<PathBuf>, E> {
    let mut seen = FxHashSet::default();
    specs.into_iter().try_for_each(|spec| {
        let (spec, roots) = spec?;
        roots.iter().filter(|root| root.exists()).try_for_each(|root| {
            entries(root).try_for_each(|entry| {
                let entry = entry?;
                let relative = Path::new(spec.destination()).join(within(root, &entry));
                parents(&relative, &mut seen, &mut apply)?;
                let directory = entry.file_type().is_dir();
                if seen.contains(&relative) {
                    return if directory { Ok(()) } else { Err(duplicate(&relative).into()) };
                }
                let (file, dir) = spec.permissions();
                apply(
                    &relative,
                    if directory {
                        Node::Directory(dir)
                    } else {
                        Node::File(entry.path(), file)
                    },
                )?;
                seen.insert(relative);
                Ok::<_, E>(())
            })
        })
    })?;
    Ok(seen)
}

fn parents<E>(
    relative: &Path,
    seen: &mut FxHashSet<PathBuf>,
    apply: &mut impl FnMut(&Path, Node<'_>) -> Result<(), E>,
) -> Result<(), E> {
    let parent = relative.parent().unwrap_or(Path::new(""));
    let depth = parent.components().count();
    (0..depth)
        .rev()
        .filter_map(|up| parent.ancestors().nth(up))
        .try_for_each(|directory| {
            if !seen.contains(directory) {
                apply(directory, Node::Directory(None))?;
                seen.insert(directory.to_path_buf());
            }
            Ok(())
        })
}

fn entries(root: &Path) -> impl Iterator<Item = Result<DirEntry, CopyError>> {
    WalkDir::new(root)
        .min_depth(usize::from(root.is_dir()))
        .sort_by_file_name()
        .into_iter()
        .map(move |entry| {
            entry.map_err(|error| CopyError::Read {
                path: error.path().unwrap_or(root).to_path_buf(),
                source: error.into(),
            })
        })
}

fn within<'e>(root: &Path, entry: &'e DirEntry) -> &'e Path {
    entry
        .path()
        .strip_prefix(root)
        .ok()
        .filter(|relative| !relative.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new(entry.file_name()))
}

fn duplicate(relative: &Path) -> CopyError {
    CopyError::Duplicate {
        entry: relative
            .iter()
            .map(|part| part.to_string_lossy())
            .join(ENTRY_SEPARATOR),
    }
}
