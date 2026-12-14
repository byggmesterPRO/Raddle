use std::fmt::{self, Display, Formatter};

use super::{
    config::{
        CAUSE_PREFIX, CAUSE_SEPARATOR, EVENT_INDENT, FAILED, FRAME_PREFIX, LOCATION_PREFIX, MODULE_SEPARATOR,
        NATIVE_LINE, NATIVE_METHOD, NESTED_SEPARATOR, NO_FILE, PACKAGE_SEPARATOR, PATH_SEPARATOR, SHARED_PREFIX,
        SHARED_SUFFIX, UNKNOWN_LINE, UNKNOWN_SOURCE,
    },
    results::{Outcome, Results},
};

#[must_use]
pub fn failures<'r>(results: &'r Results<'_>) -> impl Display + 'r {
    fmt::from_fn(move |f| {
        results.cases().try_for_each(|case| {
            let Outcome::Failed(failure) = case.outcome() else {
                return Ok(());
            };
            let (class, trace) = (case.class(), failure.trace());
            writeln!(f, "\n{}{PATH_SEPARATOR}{} {FAILED}", Nested(class), case.name())?;
            let mut end = 0;
            trace
                .split(CAUSE_SEPARATOR)
                .enumerate()
                .try_for_each(|(index, section)| {
                    end += section.len() + if index == 0 { 0 } else { CAUSE_SEPARATOR.len() };
                    let header = section.lines().next().unwrap_or_default();
                    let kind = if index == 0 {
                        failure.kind()
                    } else {
                        header.split_once(':').map_or(header, |(kind, _)| kind).trim()
                    };
                    let cause = if index == 0 { "" } else { CAUSE_PREFIX };
                    let width = EVENT_INDENT * (index + 1);
                    write!(f, "{:width$}{cause}{kind}", "")?;
                    location(&trace[..end], class).map_or(Ok(()), |frame| write!(f, "{LOCATION_PREFIX}{frame}"))?;
                    writeln!(f)
                })
        })
    })
}

#[must_use]
pub fn summary<'r>(results: &'r Results<'_>) -> impl Display + 'r {
    fmt::from_fn(move |f| {
        let tally = results.tally();
        if tally.failed() == 0 {
            return Ok(());
        }
        let plural = if tally.tests() == 1 { "" } else { "s" };
        write!(
            f,
            "\n{} test{plural} completed, {} failed",
            tally.tests(),
            tally.failed()
        )?;
        if tally.skipped() > 0 {
            write!(f, ", {} skipped", tally.skipped())?;
        }
        writeln!(f)
    })
}

struct Nested<'c>(&'c str);

impl Display for Nested<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let simple = self
            .0
            .rsplit_once(PACKAGE_SEPARATOR)
            .map_or(self.0, |(_, simple)| simple);
        simple
            .split(NESTED_SEPARATOR)
            .enumerate()
            .try_for_each(|(index, name)| {
                if index > 0 {
                    f.write_str(PATH_SEPARATOR)?;
                }
                f.write_str(name)
            })
    }
}

#[derive(Clone, Copy)]
struct Frame<'t> {
    class: &'t str,
    file: &'t str,
    line: &'t str,
}

impl Display for Frame<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

impl<'t> Frame<'t> {
    fn parse(line: &'t str) -> Option<Self> {
        let (call, location) = line
            .strip_prefix(FRAME_PREFIX)?
            .trim_end()
            .strip_suffix(')')?
            .split_once('(')?;
        let call = call.rsplit_once(MODULE_SEPARATOR).map_or(call, |(_, call)| call);
        let (class, _) = call.rsplit_once(PACKAGE_SEPARATOR)?;
        let (file, line) = match location.rsplit_once(':') {
            Some((file, line)) if line.bytes().all(|byte| byte.is_ascii_digit()) => (file, line),
            _ if location == NATIVE_METHOD => (NO_FILE, NATIVE_LINE),
            _ if location == UNKNOWN_SOURCE => (NO_FILE, UNKNOWN_LINE),
            _ => (location, UNKNOWN_LINE),
        };
        Some(Self { class, file, line })
    }

    fn belongs(self, class: &str) -> bool {
        self.class.strip_prefix(class).is_some_and(|suffix| {
            suffix.is_empty()
                || (suffix.len() > 1
                    && suffix.starts_with(NESTED_SEPARATOR)
                    && suffix.bytes().all(|byte| byte == b'$' || byte.is_ascii_digit()))
        })
    }
}

fn location<'t>(sections: &'t str, class: &str) -> Option<Frame<'t>> {
    let (mut first, mut window) = (None, None);
    for piece in sections.rsplit(CAUSE_SEPARATOR) {
        let shared = piece
            .lines()
            .find_map(|line| line.strip_prefix(SHARED_PREFIX)?.trim_end().strip_suffix(SHARED_SUFFIX))
            .and_then(|count| count.parse().ok())
            .unwrap_or(0);
        let own = piece.lines().filter_map(Frame::parse).count();
        let skip = window.map_or(0, |(tail, offset): (usize, usize)| {
            (own + shared).saturating_sub(tail) + offset
        });
        let found = piece
            .lines()
            .filter_map(Frame::parse)
            .skip(skip)
            .inspect(|frame| {
                first.get_or_insert(*frame);
            })
            .find(|frame| frame.belongs(class));
        if found.is_some() {
            return found;
        }
        if shared == 0 {
            break;
        }
        window = Some((shared, skip.saturating_sub(own)));
    }
    first
}
