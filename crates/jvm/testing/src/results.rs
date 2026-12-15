use std::{
    ffi::OsStr,
    fmt::{self, Display},
    fs, iter,
    path::{Path, PathBuf},
};

use roxmltree::{Document, Node};

use super::{
    config::{DISPLAY_NAME, FAILURES, REPORT_ENTRY, REPORT_PREFIX, SKIPPED, STDERR, STDOUT, TESTCASE, XML_EXTENSION},
    error::{Launcher, TestError, Unavailable},
};

#[derive(Debug, Default)]
pub struct Launched {
    reports: Vec<(PathBuf, String)>,
}

impl Launched {
    pub fn read(dir: &Path) -> Result<Self, TestError> {
        let entries = fs::read_dir(dir).map_err(|_| TestError::Worker(Unavailable(Launcher)))?;
        let mut reports = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| name.starts_with(REPORT_PREFIX) && name.ends_with(XML_EXTENSION))
            })
            .map(|path| match fs::read_to_string(&path) {
                Ok(text) => Ok((path, text)),
                Err(source) => Err(TestError::Read { path, source }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if reports.is_empty() {
            return Err(TestError::Worker(Unavailable(Launcher)));
        }
        reports.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
        Ok(Self { reports })
    }

    pub fn parse(&self) -> Result<Results<'_>, TestError> {
        self.reports
            .iter()
            .map(|(path, text)| {
                Document::parse(text).map_err(|source| TestError::Parse {
                    path: path.as_path().to_owned(),
                    source,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|suites| Results { suites })
    }
}

pub struct Results<'d> {
    suites: Vec<Document<'d>>,
}

impl<'d> Results<'d> {
    pub(crate) fn cases(&self) -> impl Iterator<Item = Case<'_, 'd>> {
        self.suites
            .iter()
            .flat_map(|suite| testcases(suite.root_element().first_element_child()))
    }

    pub(crate) fn classes(&self) -> impl Iterator<Item = Case<'_, 'd>> {
        self.cases()
            .filter(|case| case.previous().is_none_or(|previous| previous.class() != case.class()))
    }

    pub(crate) fn tally(&self) -> Tally {
        Tally::of(self.cases())
    }
}

fn testcases<'a, 'd>(first: Option<Node<'a, 'd>>) -> impl Iterator<Item = Case<'a, 'd>> {
    iter::successors(first, Node::next_sibling_element)
        .filter(|node| node.has_tag_name(TESTCASE))
        .map(Case)
}

#[derive(Clone, Copy)]
pub(crate) struct Case<'a, 'd>(Node<'a, 'd>);

impl<'a, 'd> Case<'a, 'd> {
    pub(crate) fn name(self) -> &'a str {
        self.elements(STDOUT)
            .next()
            .and_then(|attributes| attributes.text())
            .and_then(|text| text.lines().find_map(|line| line.strip_prefix(DISPLAY_NAME)))
            .or_else(|| self.0.attribute("name"))
            .unwrap_or_default()
    }

    pub(crate) fn method(self) -> &'a str {
        self.0.attribute("name").unwrap_or_default()
    }

    pub(crate) fn class(self) -> &'a str {
        self.0.attribute("classname").unwrap_or_default()
    }

    pub(crate) fn host(self) -> &'a str {
        self.0
            .parent_element()
            .and_then(|suite| suite.attribute("hostname"))
            .unwrap_or_default()
    }

    pub(crate) fn millis(self) -> u64 {
        let time = self.0.attribute("time").unwrap_or_default();
        let (whole, fraction) = time.split_once('.').unwrap_or((time, ""));
        digits(whole)
            .chain(digits(fraction).chain(iter::repeat(0)).take(3))
            .fold(0, |total: u64, digit| total.saturating_mul(10).saturating_add(digit))
    }

    fn previous(self) -> Option<Self> {
        iter::successors(self.0.prev_sibling_element(), Node::prev_sibling_element)
            .find(|node| node.has_tag_name(TESTCASE))
            .map(Self)
    }

    pub(crate) fn outcome(self) -> Outcome<'a, 'd> {
        self.0
            .children()
            .find(Node::is_element)
            .map_or(Outcome::Passed, |child| {
                if FAILURES.iter().any(|&tag| child.has_tag_name(tag)) {
                    Outcome::Failed(Failure(child))
                } else if child.has_tag_name(SKIPPED) {
                    Outcome::Skipped
                } else {
                    Outcome::Passed
                }
            })
    }

    pub(crate) fn class_cases(self) -> impl Iterator<Item = Self> {
        testcases(Some(self.0)).take_while(move |case| case.class() == self.class())
    }

    fn elements(self, tag: &'a str) -> impl Iterator<Item = Node<'a, 'd>> {
        self.0.children().filter(move |child| child.has_tag_name(tag))
    }

    pub(crate) fn output(self, stream: Output) -> impl Iterator<Item = &'a str> {
        self.elements(stream.tag())
            .skip(stream.attributes())
            .filter_map(|child| child.text())
            .map(|text| {
                let text = text.strip_prefix('\n').unwrap_or(text);
                text.strip_suffix('\n').unwrap_or(text)
            })
            .filter(|text| !text.is_empty() && !text.starts_with(REPORT_ENTRY))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Output {
    Out,
    Err,
}

impl Output {
    pub(crate) const fn tag(self) -> &'static str {
        match self {
            Self::Out => STDOUT,
            Self::Err => STDERR,
        }
    }

    const fn attributes(self) -> usize {
        match self {
            Self::Out => 1,
            Self::Err => 0,
        }
    }
}

pub(crate) enum Outcome<'a, 'd> {
    Passed,
    Skipped,
    Failed(Failure<'a, 'd>),
}

#[derive(Clone, Copy)]
pub(crate) struct Failure<'a, 'd>(Node<'a, 'd>);

impl<'a> Failure<'a, '_> {
    pub(crate) fn kind(self) -> &'a str {
        self.0.attribute("type").unwrap_or_default()
    }

    pub(crate) fn message(self) -> impl Display {
        fmt::from_fn(move |f| match self.0.attribute("message") {
            Some(message) => write!(f, "{}: {message}", self.kind()),
            None => f.write_str(self.kind()),
        })
    }

    pub(crate) fn trace(self) -> &'a str {
        self.0.text().unwrap_or_default()
    }
}

fn digits(text: &str) -> impl Iterator<Item = u64> {
    text.bytes()
        .filter(u8::is_ascii_digit)
        .map(|digit| u64::from(digit - b'0'))
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tally {
    tests: u64,
    failed: u64,
    skipped: u64,
    millis: u64,
}

impl Tally {
    pub(crate) fn of<'a, 'd: 'a>(cases: impl Iterator<Item = Case<'a, 'd>>) -> Self {
        cases.fold(Self::default(), |tally, case| {
            let outcome = case.outcome();
            Self {
                tests: tally.tests + 1,
                failed: tally.failed + u64::from(matches!(outcome, Outcome::Failed(_))),
                skipped: tally.skipped + u64::from(matches!(outcome, Outcome::Skipped)),
                millis: tally.millis.saturating_add(case.millis()),
            }
        })
    }

    pub(crate) const fn tests(self) -> u64 {
        self.tests
    }

    pub(crate) const fn failed(self) -> u64 {
        self.failed
    }

    pub(crate) const fn skipped(self) -> u64 {
        self.skipped
    }

    pub(crate) const fn millis(self) -> u64 {
        self.millis
    }
}
