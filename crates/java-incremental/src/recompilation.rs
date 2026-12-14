use std::{
    iter,
    path::{Path, PathBuf},
};

use rustc_hash::FxHashMap;

use super::{
    Cause, Digest, analysis,
    cause::Change,
    class_set::{ClassSet, Set},
    config::{
        CLASS_EXTENSION, HEADER_EXTENSION, HEADER_SEPARATOR, INNER_CLASS_SEPARATOR, JAVA_EXTENSION,
        PACKAGE_SEPARATOR,
    },
};

#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub(crate) relative: &'a str,
    pub(crate) digest: Digest,
}

#[derive(Debug, Default)]
pub struct Recompilation<'a> {
    classes: Set<'a>,
    stems: Set<'a>,
}

impl<'a> Source<'a> {
    #[must_use]
    pub const fn new(relative: &'a str, digest: Digest) -> Self {
        Self { relative, digest }
    }
}

pub(crate) fn recompile<'a>(
    (output, previous): (&ClassSet<'a>, &ClassSet<'a>),
    digests: &mut FxHashMap<&'a str, Digest>,
    classpath: &ClassSet<'a>,
    sources: &[Source<'a>],
    processors: bool,
) -> Result<Recompilation<'a>, Cause<'a>> {
    let processing = processors.then_some(Cause::Processing);
    let mut spec = Recompilation::default();
    spec.classes
        .extend(analysis::classpath(classpath, previous, output, processing)?.into_all());
    sources.iter().try_for_each(|source| {
        let change = match digests.remove(source.relative) {
            None => Some(Change::Added),
            Some(digest) => (digest != source.digest).then_some(Change::Modified),
        };
        change.map_or(Ok(()), |change| spec.change(output, processing, source.relative, change))
    })?;
    digests
        .drain()
        .try_for_each(|(relative, _)| spec.change(output, processing, relative, Change::Removed))?;
    spec.stems.extend(spec.classes.iter().flat_map(|&class| {
        let outer = class
            .find(INNER_CLASS_SEPARATOR)
            .filter(|&at| at > 0)
            .and_then(|at| class.get(..at));
        iter::once(class).chain(outer)
    }));
    Ok(spec)
}

impl<'a> Recompilation<'a> {
    fn change(
        &mut self,
        output: &ClassSet<'a>,
        processing: Option<Cause<'a>>,
        relative: &'a str,
        change: Change,
    ) -> Result<(), Cause<'a>> {
        let Some(class) = relative.strip_suffix(JAVA_EXTENSION) else {
            let name = relative.rsplit(PACKAGE_SEPARATOR).next().unwrap_or(relative);
            return processing.map_or(Ok(()), |_| Err(Cause::Resource(name, change)));
        };
        self.classes.insert(class);
        let constant = (!output.constants(class).is_empty()).then_some(class);
        self.classes
            .extend(analysis::transitive(output, processing, iter::once(class), constant)?.into_all());
        if change != Change::Removed {
            self.stems.insert(class);
        }
        Ok(())
    }

    #[must_use]
    pub fn compiles(&self, source: &Source<'_>) -> bool {
        source
            .relative
            .strip_suffix(JAVA_EXTENSION)
            .is_some_and(|stem| self.stems.contains(stem))
    }

    #[must_use]
    pub fn classes(&self) -> usize {
        self.classes.len()
    }

    pub fn delete<'p, E>(
        &self,
        dirs: impl IntoIterator<Item = &'p Path>,
        mut remove: impl FnMut(&Path, &Path) -> Result<bool, E>,
    ) -> Result<(), E> {
        let mut path = PathBuf::new();
        let mut header = String::new();
        dirs.into_iter().filter(|dir| dir.is_dir()).try_for_each(|dir| {
            self.classes.iter().try_for_each(|class| {
                remove(dir, stale(&mut path, dir, class, CLASS_EXTENSION))?;
                header.clear();
                header.extend(class.chars().map(|character| {
                    if matches!(character, PACKAGE_SEPARATOR | INNER_CLASS_SEPARATOR) {
                        HEADER_SEPARATOR
                    } else {
                        character
                    }
                }));
                remove(dir, stale(&mut path, dir, &header, HEADER_EXTENSION)).map(drop)
            })?;
            self.stems
                .iter()
                .try_for_each(|stem| remove(dir, stale(&mut path, dir, stem, JAVA_EXTENSION)).map(drop))
        })
    }
}

fn stale<'p>(path: &'p mut PathBuf, dir: &Path, name: &str, extension: &str) -> &'p Path {
    path.as_mut_os_string().clear();
    path.push(dir);
    path.push(name);
    path.as_mut_os_string().push(extension);
    path
}
