use std::{
    fmt::{self, Display},
    fs::{self, File},
    io::{self, BufWriter, ErrorKind, Write},
    marker::PhantomData,
    path::{Path, PathBuf},
    process::Command as Process,
};

use itertools::Itertools;
use raddle_deps::Session;
use raddle_java_modules::inferred;
use raddle_model::{Build, JavaTool, Javadoc, TaskId};

use super::{
    ActionError,
    config::{
        CLASSPATH_SEPARATOR, JAVADOC_CLASSPATH, JAVADOC_DESTINATION, JAVADOC_DOC_TITLE, JAVADOC_MODULE_PATH,
        JAVADOC_NO_TIMESTAMP, JAVADOC_OPTIONS_FILE, JAVADOC_QUIET, JAVADOC_WINDOW_TITLE, LINE_SEPARATOR,
        TEMPORARY_DIRECTORY,
    },
    created, entries, fingerprint, launched, operations, sources::module_roots, toolchain,
};

struct Core;
struct Standard;
struct Sources;

struct OptionsFile<W, S> {
    out: W,
    stage: PhantomData<S>,
}

struct Quoted<'w, W> {
    out: &'w mut W,
    result: io::Result<()>,
}

impl<W: Write> fmt::Write for Quoted<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.result = text.split(LINE_SEPARATOR).enumerate().try_for_each(|(index, line)| {
            if index > 0 {
                write!(self.out, "\\{LINE_SEPARATOR}")?;
            }
            line.as_bytes()
                .split_inclusive(|byte| matches!(byte, b'\\' | b'\''))
                .try_for_each(|chunk| match chunk.split_last() {
                    Some((&last @ (b'\\' | b'\''), head)) => self
                        .out
                        .write_all(head)
                        .and_then(|()| self.out.write_all(&[b'\\', last])),
                    _ => self.out.write_all(chunk),
                })
        });
        self.result.as_ref().map(|&()| ()).map_err(|_| fmt::Error)
    }
}

impl<W: Write, S> OptionsFile<W, S> {
    fn next<T>(self) -> OptionsFile<W, T> {
        OptionsFile {
            out: self.out,
            stage: PhantomData,
        }
    }

    fn flag(&mut self, option: &str) -> io::Result<()> {
        write!(self.out, "-{option} {LINE_SEPARATOR}")
    }

    fn option(&mut self, option: &str, value: &impl Display) -> io::Result<()> {
        write!(self.out, "-{option} ")?;
        self.value(value)?;
        self.out.write_all(LINE_SEPARATOR.as_bytes())
    }

    fn value(&mut self, value: &impl Display) -> io::Result<()> {
        self.out.write_all(b"'")?;
        let mut quoted = Quoted {
            out: &mut self.out,
            result: Ok(()),
        };
        let formatted = fmt::Write::write_fmt(&mut quoted, format_args!("{value}"));
        quoted.result?;
        formatted.map_err(|_| io::Error::from(ErrorKind::InvalidData))?;
        self.out.write_all(b"'")
    }
}

impl<W: Write> OptionsFile<W, Core> {
    const fn new(out: W) -> Self {
        Self {
            out,
            stage: PhantomData,
        }
    }

    fn core(mut self, [classpath, module_path]: [&[PathBuf]; 2]) -> io::Result<OptionsFile<W, Standard>> {
        let mut buffer = [0; 4];
        let separator: &str = CLASSPATH_SEPARATOR.encode_utf8(&mut buffer);
        [(JAVADOC_CLASSPATH, classpath), (JAVADOC_MODULE_PATH, module_path)]
            .into_iter()
            .filter(|(_, paths)| !paths.is_empty())
            .try_for_each(|(option, paths)| {
                self.option(option, &paths.iter().map(|path| path.display()).format(separator))
            })?;
        self.flag(JAVADOC_QUIET)?;
        Ok(self.next())
    }
}

impl<W: Write> OptionsFile<W, Standard> {
    fn standard(mut self, destination: &Path, title: &str) -> io::Result<OptionsFile<W, Sources>> {
        self.option(JAVADOC_DESTINATION, &destination.display())?;
        if !title.is_empty() {
            self.option(JAVADOC_WINDOW_TITLE, &title)?;
            self.option(JAVADOC_DOC_TITLE, &title)?;
        }
        self.flag(JAVADOC_NO_TIMESTAMP)?;
        Ok(self.next())
    }
}

impl<W: Write> OptionsFile<W, Sources> {
    fn sources(mut self, sources: &[PathBuf]) -> io::Result<W> {
        sources.iter().try_for_each(|source| {
            self.value(&source.display())?;
            self.out.write_all(LINE_SEPARATOR.as_bytes())
        })?;
        Ok(self.out)
    }
}

pub fn command(
    (build, session): (&Build, &Session),
    dir: &Path,
    task: TaskId,
    javadoc: &Javadoc,
) -> Result<(Process, PathBuf, PathBuf), ActionError> {
    let executable = toolchain(build, task)?.tool(JavaTool::Javadoc);
    operations::delete(dir, [&javadoc.destination])?;
    let destination = created(dir.join(javadoc.destination.as_ref()))?;
    let roots = fingerprint::roots((build, session), dir, &javadoc.source)?;
    let module = !module_roots(javadoc.infer_module_path, &roots).is_empty();
    let classpath = entries(fingerprint::roots((build, session), dir, &javadoc.classpath)?)?;
    let [classpath, module_path] = inferred(module, classpath);
    let sources = fingerprint::files(roots)?;
    let name = build.tasks().path(task).name().unwrap_or_default();
    let file = dir.join(TEMPORARY_DIRECTORY).join(name).join(JAVADOC_OPTIONS_FILE);
    let written = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| File::create(&file))
        .and_then(|out| {
            OptionsFile::new(BufWriter::new(out))
                .core([&classpath, &module_path])?
                .standard(&destination, &javadoc.title)?
                .sources(&sources)?
                .flush()
        });
    if let Err(source) = written {
        return Err(ActionError::JavadocOptions { source });
    }
    Ok((launched(&executable, &file), executable, file))
}
