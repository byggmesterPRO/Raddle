pub mod compile;
pub mod development;
pub mod javac;
pub mod javadoc;
pub mod launch;
pub mod scripts;
mod sources;
pub mod test;

use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command as Process,
};

use itertools::Itertools;
use raddle_deps::File as Root;
use raddle_model::{Build, TaskId, Toolchain};

use super::{
    ActionError, Exited, config,
    config::ARGUMENTS_FILE_PREFIX,
    fingerprint,
    history::{Record, Snapshot},
    job::{Shared, spawn},
    operations,
};

fn toolchain(build: &Build, task: TaskId) -> Result<&Toolchain, ActionError> {
    build.toolchain(task).map_err(ActionError::Toolchain)
}

fn escaped(out: &mut impl Write, word: &str) -> io::Result<()> {
    word.as_bytes()
        .split_inclusive(|byte| matches!(byte, b'\\' | b'"'))
        .try_for_each(|chunk| match chunk.split_last() {
            Some((&last @ (b'\\' | b'"'), head)) => out.write_all(head).and_then(|()| out.write_all(&[b'\\', last])),
            _ => out.write_all(chunk),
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
    Ok(operations::expand(roots)?.into_iter().unique().collect())
}
