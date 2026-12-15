mod config;
mod detect;
mod error;
mod events;
mod filter;
mod framework;
mod report;
mod results;
mod xml;

use std::{
    fmt,
    fs::{self, DirEntry, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use config::{
    CLASS_OPTION, ENGINE_OPTION, EXCLUDE_TAG_OPTION, INCLUDE_TAG_OPTION, INDEX_FILE, LAUNCHER, METHODS_OPTION,
    REPORT_PREFIX, REPORTS_OPTION, SAFE_REPLACEMENT, STALE_PREFIX, UNSAFE_CHARACTERS, XML_EXTENSION,
};

pub use error::{Launcher, TestError, Unavailable};
pub use events::{failures, summary};
pub use filter::Filter;
pub use framework::Framework;
pub use results::{Launched, Results};

pub fn launcher(
    dirs: &[PathBuf],
    (filter, (framework, includes, excludes)): (Filter<'_>, (Framework, &[String], &[String])),
    reports: &Path,
    mut argument: impl FnMut(fmt::Arguments<'_>) -> io::Result<()>,
) -> io::Result<usize> {
    LAUNCHER.iter().try_for_each(|word| argument(format_args!("{word}")))?;
    argument(format_args!("{REPORTS_OPTION}{}", reports.display()))?;
    if let Some(engine) = framework.engine() {
        argument(format_args!("{ENGINE_OPTION}{engine}"))?;
    }
    includes
        .iter()
        .try_for_each(|tag| argument(format_args!("{INCLUDE_TAG_OPTION}{tag}")))?;
    excludes
        .iter()
        .try_for_each(|tag| argument(format_args!("{EXCLUDE_TAG_OPTION}{tag}")))?;
    if let Some(methods) = filter.methods() {
        argument(format_args!("{METHODS_OPTION}{methods}"))?;
    }
    detect::classes(dirs, filter, |class| argument(format_args!("{CLASS_OPTION}{class}")))
}

pub fn write(
    results: &Results<'_>,
    (junit, html): (&Path, &Path),
    (started, task): (SystemTime, &dyn fmt::Display),
) -> Result<(), TestError> {
    fs::create_dir_all(junit).map_err(|source| TestError::Write {
        path: junit.to_path_buf(),
        source,
    })?;
    fs::read_dir(junit)
        .into_iter()
        .flatten()
        .flatten()
        .filter(stale)
        .for_each(|entry| fs::remove_file(entry.path()).unwrap_or_default());
    let mut name = String::new();
    results.classes().try_for_each(|first| {
        name.clear();
        name.push_str(REPORT_PREFIX);
        name.extend(first.class().chars().map(|character| {
            if character.is_control() || UNSAFE_CHARACTERS.contains(&character) {
                SAFE_REPLACEMENT
            } else {
                character
            }
        }));
        name.push_str(XML_EXTENSION);
        let path = junit.join(&name);
        file(&path, |out| xml::suite(out, first, started)).map_err(|source| TestError::Xml {
            class: first.class().to_owned(),
            path,
            source,
        })
    })?;
    report::write(html, results, task, started).map_err(|source| TestError::Write {
        path: html.join(INDEX_FILE),
        source,
    })
}

pub fn verdict(
    results: &Results<'_>,
    filter: Filter<'_>,
    html: &Path,
    ignore_failures: bool,
) -> Result<Option<TestError>, TestError> {
    let tally = results.tally();
    if tally.failed() > 0 {
        let failing = TestError::Failing(html.join(INDEX_FILE));
        return if ignore_failures {
            Ok(Some(failing))
        } else {
            Err(failing)
        };
    }
    match (tally.tests(), filter.unfiltered()) {
        (0, true) => Err(TestError::NoDiscovered),
        (0, false) => Err(TestError::NoMatching(filter.reasons().to_string())),
        _ => Ok(None),
    }
}

fn stale(entry: &DirEntry) -> bool {
    let name = entry.file_name();
    let name = name.to_string_lossy();
    name.starts_with(STALE_PREFIX) && name.ends_with(XML_EXTENSION) && entry.path().is_file()
}

fn file(path: &Path, content: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    let mut out = BufWriter::new(File::create(path)?);
    content(&mut out)?;
    out.flush()
}
