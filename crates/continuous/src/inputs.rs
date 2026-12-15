use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use raddle_model::{Build, Declared, FilePattern, FileSource, STATE_DIR, TaskId};
use raddle_walk::Named;

type Patterns<'b> = HashMap<(&'b Path, &'b str), &'b FilePattern>;

/// What the tasks of a build read, also files that were not there.
pub(crate) struct Inputs<'b> {
    named: Vec<Named<'b>>,
    /// The inputs the build does not spell by their project directory and the case on disk, behind where they are.
    aliases: Vec<(PathBuf, usize)>,
}

impl<'b> Inputs<'b> {
    /// `None` when the tasks read nothing. `spelled` gives a place on disk as it is in its project directory.
    pub(crate) fn new(
        build: &'b Build,
        tasks: impl Iterator<Item = TaskId>,
        spelled: impl Fn(&Path) -> Option<PathBuf>,
    ) -> Option<Self> {
        let named = tasks
            .fold(Patterns::new(), |patterns, task| patterned(build, task, patterns))
            .into_iter()
            .filter_map(|((dir, _), pattern)| Named::new(dir, pattern))
            .collect::<Vec<_>>();
        let aliases = named
            .iter()
            .enumerate()
            .filter_map(|(index, input)| dunce::canonicalize(input.base()).ok().map(|place| (place, index)))
            .filter(|(place, index)| spelled(place).is_none_or(|path| path != named[*index].base()))
            .collect();
        (!named.is_empty()).then_some(Self { named, aliases })
    }

    /// The other ways the build spells a path.
    pub(crate) fn spellings(&self, path: &Path) -> impl Iterator<Item = PathBuf> {
        self.aliases.iter().filter_map(move |(place, index)| {
            let relative = path.strip_prefix(place).ok()?;
            Some(joined(self.named[*index].base(), relative))
        })
    }

    /// Whether an input names a file. Raddle's own state, in whichever project, is no input.
    pub(crate) fn name(&self, file: &Path) -> bool {
        !file.components().any(|part| part.as_os_str() == STATE_DIR) && self.named.iter().any(|input| input.names(file))
    }
}

pub(crate) fn joined(dir: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        dir.to_path_buf()
    } else {
        dir.join(relative)
    }
}

/// Adds the patterns of a task's inputs, each once, as many tasks share theirs.
fn patterned<'b>(build: &'b Build, task: TaskId, mut patterns: Patterns<'b>) -> Patterns<'b> {
    let tasks = build.tasks();
    let dir = build.projects().dir(tasks.project(task));
    let mut add = |dir: &'b Path, pattern: &'b FilePattern| {
        patterns.insert((dir, pattern.as_ref()), pattern);
    };
    let spec = tasks.spec(task);
    spec.inputs().chain(spec.sources()).for_each(|source| match source {
        FileSource::Pattern(pattern) => add(dir, pattern),
        FileSource::Outputs(task) => {
            let dir = build.projects().dir(tasks.project(*task));
            tasks.spec(*task).outputs().for_each(|pattern| add(dir, pattern));
        }
        FileSource::Configuration(configuration, _) => build
            .configurations()
            .dependencies(*configuration)
            .filter_map(|declared| match declared {
                Declared::Files(patterns) => Some(patterns),
                _ => None,
            })
            .flatten()
            .for_each(|pattern| add(dir, pattern)),
    });
    patterns
}
