mod config;
mod macros;

use std::{
    env::consts::EXE_EXTENSION,
    fs, io,
    path::{Component, Path},
};

pub use indoc::indoc;
pub use insta;
use tempfile::{Builder, TempDir};

use config::{BINARIES, FILE_MARKER, OS_MARKERS, OS_PLACEHOLDER};

pub fn unpack(fixture: &str) -> io::Result<TempDir> {
    let dir = Builder::new().prefix("fixture").tempdir()?;
    let fixture = format!("\n{fixture}");
    let mut files = fixture.split(FILE_MARKER);
    if files.next().is_some_and(|preamble| !preamble.trim().is_empty()) {
        return Err(invalid("text before the first file marker"));
    }
    files.try_for_each(|file| {
        let (name, text) = file.split_once('\n').unwrap_or((file, ""));
        let name = Path::new(name.trim());
        if !name
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        {
            return Err(invalid("file names must be relative and stay inside the fixture"));
        }
        write(&dir.path().join(name), text)
    })?;
    Ok(dir)
}

pub fn executables(root: &Path) -> io::Result<()> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        fs::read_dir(&dir)?.try_for_each(|entry| {
            let path = entry?.path();
            match (path.is_dir(), dir.ends_with(BINARIES)) {
                (true, _) => {
                    pending.push(path);
                    Ok(())
                }
                (false, true) => fs::rename(&path, path.with_extension(EXE_EXTENSION)),
                (false, false) => Ok(()),
            }
        })?;
    }
    Ok(())
}

#[must_use]
pub fn without_os(message: &str) -> String {
    let (start, end) = OS_MARKERS;
    let os = message
        .split_once(start)
        .and_then(|(_, rest)| rest.split_once(end))
        .map(|(os, _)| os);
    os.map_or_else(
        || message.to_owned(),
        |os| message.replace(&format!("{start}{os}{end}"), &format!("{start}{OS_PLACEHOLDER}{end}")),
    )
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::write(path, text)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
