pub mod javac;
pub mod javadoc;
pub mod launch;
pub mod scripts;

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command as Process,
};

use itertools::Itertools;
use raddle_deps::File as Root;
use raddle_model::{Build, JavaTool, TaskId, Toolchain};

use super::{
    ActionError, Calculation, config, config::ARGUMENTS_FILE_PREFIX, fingerprint, history::Record, operations,
};

fn toolchain(build: &Build, task: TaskId, tool: JavaTool) -> Result<&Toolchain, ActionError> {
    build.toolchain(task).map_err(|source| {
        ActionError::Toolchain(Calculation {
            task: build.tasks().path(task).to_string(),
            property: tool.property(),
            source,
        })
    })
}

fn launched(executable: &Path, file: &Path) -> Process {
    let mut argument = OsString::from(ARGUMENTS_FILE_PREFIX);
    argument.push(file);
    let mut process = Process::new(executable);
    process.arg(argument);
    process
}

fn created(directory: PathBuf) -> Result<PathBuf, ActionError> {
    match fs::create_dir_all(&directory) {
        Ok(()) => Ok(directory),
        Err(source) => Err(ActionError::CreateDirectory {
            path: directory,
            source,
        }),
    }
}

fn entries(roots: Vec<Root<'_>>) -> Result<Vec<PathBuf>, ActionError> {
    let entries = roots.into_iter().try_fold(Vec::new(), |mut entries, root| {
        match root {
            Root::Path(path) => entries.push(path),
            Root::Pattern(dir, pattern) if pattern.is_path() => entries.push(dir.join(pattern.as_ref())),
            root @ Root::Pattern(..) => entries.extend(fingerprint::files([root])?),
        }
        Ok::<_, ActionError>(entries)
    })?;
    Ok(entries.into_iter().unique().collect())
}
