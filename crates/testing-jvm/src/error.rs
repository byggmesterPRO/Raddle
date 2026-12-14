use std::{
    fmt::{self, Display},
    io,
    path::{Path, PathBuf},
};

use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum TestError {
    #[error("There were failing tests. See the report at: {}", clickable(.0))]
    Failing(PathBuf),
    #[error(
        "There are test sources present and no filters are applied, but the test task did not discover any tests to execute. This is likely due to a misconfiguration. Please check your test configuration. If this is not a misconfiguration, this error can be disabled by setting the 'failOnNoDiscoveredTests' property to false."
    )]
    NoDiscovered,
    #[error("No tests found for given includes: {0}")]
    NoMatching(String),
    #[error("Test process encountered an unexpected problem.")]
    Worker(#[source] Unavailable),
    #[error("Could not read test results '{}'.", .path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not parse test results '{}'.", .path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: roxmltree::Error,
    },
    #[error("Could not write XML test results for {class} to file {}.", .path.display())]
    Xml {
        class: String,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not write to file '{}'.", .path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[derive(Debug, Error)]
#[error(
    "Failed to load JUnit Platform.  Please ensure that all JUnit Platform dependencies are available on the test's runtime classpath, including the JUnit Platform launcher."
)]
pub struct Unavailable(#[source] pub Launcher);

#[derive(Debug, Error)]
#[error(
    "Raddle runs tests with the JUnit Platform console launcher: add 'org.junit.platform:junit-platform-console' to the test runtime classpath, for example with testRuntimeOnly, and run with --info to see the launcher's output."
)]
pub struct Launcher;

fn clickable(path: &Path) -> impl Display + '_ {
    fmt::from_fn(move |f| match Url::from_file_path(path) {
        Ok(url) => url.fmt(f),
        Err(()) => path.display().fmt(f),
    })
}
