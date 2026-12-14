use std::{
    fmt::{self, Write as _},
    fs::{self, File},
    io::{self, BufWriter, ErrorKind, Write},
    mem,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use raddle_deps::Session;
use raddle_model::{Build, JavaTool, Test};
use raddle_plan::NodeId;
use raddle_testing_jvm::{self as testing, Filter, Launched};

use super::{
    ActionError, Exited, LogLevel, Shared,
    config::{
        CLASSPATH_FLAG, CLASSPATH_SEPARATOR, QUOTED_CHARACTER, TEMPORARY_DIRECTORY, TEST_ARGUMENTS_FILE,
        TEST_REPORTS_DIRECTORY,
    },
    entries, escaped, fingerprint, launched, spawn, toolchain,
};

pub fn run(
    (build, session): (&Build, &Session),
    (dir, task): (&Path, &str),
    (test, tests): (&Test, &[&str]),
    (timeout, node): (Option<Duration>, NodeId),
    shared: Shared<'_, '_>,
) -> Result<bool, ActionError> {
    let filter = Filter::new(&test.filter, tests);
    let [junit, html] = test.reports.each_ref().map(|report| dir.join(report.as_ref()));
    let temporary = dir.join(TEMPORARY_DIRECTORY).join(task);
    let reports = temporary.join(TEST_REPORTS_DIRECTORY);
    if let Err(source) = fs::remove_dir_all(&reports)
        && source.kind() != ErrorKind::NotFound
    {
        return Err(ActionError::Delete { path: reports, source });
    }
    let classes = entries(fingerprint::roots((build, session), dir, &test.classes)?)?;
    let classpath = entries(fingerprint::roots((build, session), dir, &test.classpath)?)?;
    let file = temporary.join(TEST_ARGUMENTS_FILE);
    let started = SystemTime::now();
    let selected = match arguments(&file, (&classes, &classpath), filter, &reports) {
        Ok(selected) => selected,
        Err(source) => return Err(ActionError::ArgumentsFile { path: file, source }),
    };
    let reported = if selected == 0 {
        Launched::default()
    } else {
        let java = toolchain(build)?.tool(JavaTool::Java);
        let program = java.display();
        let exit = spawn((launched(&java, &file), &program), dir, (timeout, node), shared, |code| {
            ActionError::Exit(Exited {
                program: program.to_string(),
                code,
            })
        });
        if let Err(error) = exit
            && !matches!(error, ActionError::Exit(_))
        {
            return Err(error);
        }
        Launched::read(&reports)?
    };
    let results = reported.parse()?;
    testing::write(&results, (&junit, &html), started)?;
    shared.log(node, LogLevel::Lifecycle, testing::failures(&results));
    shared.log(node, LogLevel::Quiet, testing::summary(&results));
    if let Some(warning) = testing::verdict(&results, filter, &html, test.ignore_failures)? {
        shared.log(node, LogLevel::Warn, format_args!("{warning}\n"));
    }
    Ok(true)
}

fn arguments(
    file: &Path,
    (classes, classpath): (&[PathBuf], &[PathBuf]),
    filter: Filter<'_>,
    reports: &Path,
) -> io::Result<usize> {
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    let mut written = Arguments {
        out: BufWriter::new(File::create(file)?),
        text: String::new(),
    };
    written.write(format_args!("{CLASSPATH_FLAG}"))?;
    written.write(format_args!("{}", Joined(classpath)))?;
    let selected = testing::launcher(classes, filter, reports, |argument| written.write(argument))?;
    written.out.flush().map(|()| selected)
}

struct Arguments<W> {
    out: W,
    text: String,
}

impl<W: Write> Arguments<W> {
    fn write(&mut self, argument: fmt::Arguments<'_>) -> io::Result<()> {
        let mut text = mem::take(&mut self.text);
        text.clear();
        text.write_fmt(argument).map_err(io::Error::other)?;
        let quoted = text.is_empty()
            || text.contains(|character: char| character.is_whitespace() || character == QUOTED_CHARACTER);
        let quote: &[u8] = if quoted { b"\"" } else { b"" };
        let written = self
            .out
            .write_all(quote)
            .and_then(|()| escaped(&mut self.out, &text))
            .and_then(|()| self.out.write_all(quote))
            .and_then(|()| self.out.write_all(b"\n"));
        self.text = text;
        written
    }
}

struct Joined<'p>(&'p [PathBuf]);

impl fmt::Display for Joined<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().enumerate().try_for_each(|(index, path)| {
            if index > 0 {
                f.write_char(CLASSPATH_SEPARATOR)?;
            }
            write!(f, "{}", path.display())
        })
    }
}
