use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use itertools::Itertools;
use rustc_hash::FxHashSet;
use walkdir::{DirEntry, WalkDir};

use super::{CopyError, Permissions, Spec, config::ENTRY_SEPARATOR};

#[derive(Debug, Clone, Copy)]
pub enum Node<'a> {
    Directory(Option<&'a Path>, Option<Permissions>),
    File(&'a Path, Option<Permissions>),
}

impl<'a> Node<'a> {
    pub const fn origin<'p>(self, relative: &'p Path) -> &'p Path
    where
        'a: 'p,
    {
        match self {
            Self::Directory(None, _) => relative,
            Self::Directory(Some(source), _) | Self::File(source, _) => source,
        }
    }
}

type Pending = IndexMap<PathBuf, (PathBuf, Option<Permissions>)>;

pub fn visit<'s, E: From<CopyError>>(
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
    mut apply: impl FnMut(&Path, Node<'_>) -> Result<(), E>,
) -> Result<FxHashSet<PathBuf>, E> {
    let (mut seen, mut pending) = (FxHashSet::default(), Pending::default());
    specs.into_iter().try_for_each(|spec| {
        let (spec, roots) = spec?;
        let (file, directory) = spec.permissions();
        let roots = spec.arranged(roots);
        roots.iter().filter(|root| root.exists()).try_for_each(|root| {
            let walked = root.is_dir();
            entries(root).try_for_each(|entry| {
                let entry = entry?;
                let relative = spec.placed(walked, within(root, &entry));
                if entry.file_type().is_dir() {
                    if !seen.contains(&relative) {
                        pending
                            .entry(relative)
                            .or_insert_with(|| (entry.into_path(), directory));
                    }
                    return Ok(());
                }
                if seen.contains(&relative) {
                    return Err(duplicate(&relative).into());
                }
                opened(
                    relative.parent().unwrap_or_else(|| Path::new("")),
                    &pending,
                    &mut seen,
                    &mut apply,
                )?;
                apply(&relative, Node::File(entry.path(), file))?;
                seen.insert(relative);
                Ok::<_, E>(())
            })
        })
    })?;
    pending
        .keys()
        .try_for_each(|directory| opened(directory, &pending, &mut seen, &mut apply))?;
    Ok(seen)
}

fn opened<E>(
    directory: &Path,
    pending: &Pending,
    seen: &mut FxHashSet<PathBuf>,
    apply: &mut impl FnMut(&Path, Node<'_>) -> Result<(), E>,
) -> Result<(), E> {
    let depth = directory.components().count();
    (0..depth)
        .rev()
        .filter_map(|up| directory.ancestors().nth(up))
        .try_for_each(|ancestor| {
            if seen.contains(ancestor) {
                return Ok(());
            }
            let walked = pending.get(ancestor);
            let source = walked.map(|(source, _)| source.as_path());
            apply(
                ancestor,
                Node::Directory(source, walked.and_then(|&(_, permissions)| permissions)),
            )?;
            seen.insert(ancestor.to_path_buf());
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
        entry: relative.iter().map(|part| part.to_string_lossy()).join(ENTRY_SEPARATOR),
    }
}
