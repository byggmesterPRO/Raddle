use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap, FxHashSet};

use super::{
    Cause, Digest, Source, Uses, analysis,
    cause::Change,
    class_set::{ClassSet, Located, located},
    config::{
        CLASS_EXTENSION, HEADER_EXTENSION, HEADER_SEPARATOR, INNER_CLASS_SEPARATOR, JAVA_EXTENSION, PACKAGE_SEPARATOR,
    },
    dependents::Set,
};

#[derive(Debug)]
pub struct Recompilation<'a> {
    classes: Set<'a>,
    stems: FxHashSet<Located<'a>>,
    output: ClassSet<'a>,
    uses: Option<Uses<'a>>,
    classpath: ClassSet<'a>,
}

pub(crate) fn recompile<'a>(
    (output, uses, previous): (ClassSet<'a>, Option<Uses<'a>>, ClassSet<'a>),
    mut digests: FxHashMap<&'a str, Digest>,
    (classpath, sources): (&ClassSet<'a>, &[Source<'a>]),
    processors: bool,
) -> Result<Recompilation<'a>, Cause<'a>> {
    let processing = processors.then_some(Cause::Processing);
    let mut spec = Recompilation {
        classes: Set::default(),
        stems: FxHashSet::default(),
        output,
        uses,
        classpath: previous,
    };
    let output = (&spec.output, spec.uses.as_ref());
    spec.classes
        .extend(analysis::classpath(classpath, &spec.classpath, output, processing)?.into_all());
    sources.iter().try_for_each(|source| {
        let change = match digests.remove(source.relative) {
            None => Some(Change::Added),
            Some(digest) => (digest != source.digest).then_some(Change::Modified),
        };
        change.map_or(Ok(()), |change| spec.change(processing, source.relative, change))
    })?;
    digests
        .into_iter()
        .try_for_each(|(relative, _)| spec.change(processing, relative, Change::Removed))?;
    let Recompilation {
        classes, stems, output, ..
    } = &mut spec;
    stems.extend(classes.iter().flat_map(|&class| output.sources_of(class)));
    classes.extend(stems.iter().flat_map(|&stem| output.sourced(stem)));
    Ok(spec)
}

impl<'a> Recompilation<'a> {
    fn change(&mut self, processing: Option<Cause<'a>>, relative: &'a str, change: Change) -> Result<(), Cause<'a>> {
        let Some(class) = relative.strip_suffix(JAVA_EXTENSION) else {
            let name = relative.rsplit(PACKAGE_SEPARATOR).next().unwrap_or(relative);
            return processing.map_or(Ok(()), |_| Err(Cause::Resource(name, change)));
        };
        let stem = located(relative);
        let mut classes = Set::default();
        classes.extend(self.output.sourced(stem));
        if classes.is_empty() {
            classes.insert(class);
        }
        let constant = analysis::changed_constant(&self.output, &classes);
        let found = analysis::transitive((&self.output, self.uses.as_ref()), processing, &classes, constant)?;
        self.classes.extend(classes);
        self.classes.extend(found.into_all());
        if change != Change::Removed {
            self.stems.insert(stem);
        }
        Ok(())
    }

    #[must_use]
    pub fn compiles(&self, source: &Source<'_>) -> bool {
        source.relative.ends_with(JAVA_EXTENSION) && self.stems.contains(&located(source.relative))
    }

    #[must_use]
    pub fn classes(&self) -> usize {
        self.classes.len()
    }

    /// The previous analysis, which still holds when nothing needed to be compiled.
    #[must_use]
    pub fn into_analysis(self) -> (ClassSet<'a>, Option<Uses<'a>>, ClassSet<'a>) {
        (self.output, self.uses, self.classpath)
    }

    /// The uses of constants after this compile, known only while every compile since the last full one knew them.
    #[must_use]
    pub fn into_uses(self, compiled: Option<Uses<'a>>) -> Option<Uses<'a>> {
        compiled
            .zip(self.uses)
            .map(|(compiled, previous)| compiled.merged(previous, &self.classes))
    }

    pub fn delete<'p, E>(
        &self,
        dirs: impl IntoIterator<Item = &'p Path>,
        mut remove: impl FnMut(&Path, &Path) -> Result<bool, E>,
    ) -> Result<bool, E> {
        let mut path = PathBuf::new();
        let mut header = String::new();
        dirs.into_iter()
            .filter(|dir| dir.is_dir())
            .try_fold(false, |deleted, dir| {
                let deleted = self.classes.iter().try_fold(deleted, |deleted, &class| {
                    let compiled = remove(dir, stale(&mut path, dir, ("", class), CLASS_EXTENSION))?;
                    header.clear();
                    header.extend(class.chars().map(|character| {
                        if matches!(character, PACKAGE_SEPARATOR | INNER_CLASS_SEPARATOR) {
                            HEADER_SEPARATOR
                        } else {
                            character
                        }
                    }));
                    let native = remove(dir, stale(&mut path, dir, ("", header.as_str()), HEADER_EXTENSION))?;
                    Ok::<_, E>(deleted | compiled | native)
                })?;
                self.stems.iter().try_fold(deleted, |deleted, &stem| {
                    Ok(remove(dir, stale(&mut path, dir, stem, JAVA_EXTENSION))? | deleted)
                })
            })
    }
}

fn stale<'p>(path: &'p mut PathBuf, dir: &Path, (package, name): Located<'_>, extension: &str) -> &'p Path {
    path.as_mut_os_string().clear();
    path.push(dir);
    path.push(package);
    path.push(name);
    path.as_mut_os_string().push(extension);
    path
}
