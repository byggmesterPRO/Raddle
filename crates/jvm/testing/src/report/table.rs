use std::{
    fmt::{self, Display},
    io::{self, Write},
};

use super::{
    Level, Page, Run,
    config::{FAILURES_STATUS as FAILURES, SKIPPED_STATUS as SKIPPED, SUCCESS_STATUS as SUCCESS},
    results::{Outcome, Tally},
    tabs, terse,
};

pub fn children<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let present = |wanted| {
        level
            .children(run.results)
            .any(|child| status(child, child.tally(run.results)) == wanted)
    };
    let groups = [
        present(FAILURES).then_some(("Failed", Group::Failed)),
        present(SKIPPED).then_some(("Skipped", Group::Skipped)),
        Some(("All", Group::All)),
    ];
    if groups.iter().flatten().count() == 1 {
        return table(out, level, run, Group::All);
    }
    let titles = groups.into_iter().flatten().map(|(title, _)| (title, ""));
    tabs(out, titles, |out, title| {
        let group = groups
            .into_iter()
            .flatten()
            .find(|(name, _)| *name == title)
            .map_or(Group::All, |(_, group)| group);
        table(out, level, run, group)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Failed,
    Skipped,
    All,
}

fn table<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>, group: Group) -> io::Result<()> {
    let differ = level.children(run.results).any(Level::renamed);
    out.start("table")?
        .attribute("class", "test-results sortable")?
        .start("thead")?
        .start("tr")?;
    out.element("th", "Child")?.start("th")?;
    if !differ {
        out.attribute("hidden", "")?;
    }
    out.text("Name")?.end()?;
    ["Tests", "Failures", "Skipped", "Duration"]
        .into_iter()
        .try_for_each(|title| {
            out.start("th")?
                .attribute("data-sort-default", "desc")?
                .text(title)?
                .end()
                .map(drop)
        })?;
    out.element("th", "Success rate")?.end()?.end()?.start("tbody")?;
    level.children(run.results).try_for_each(|child| {
        let tally = child.tally(run.results);
        let kept = match group {
            Group::All => true,
            Group::Failed => status(child, tally) == FAILURES,
            Group::Skipped => status(child, tally) == SKIPPED,
        };
        if !kept {
            return Ok(());
        }
        out.start("tr")?.start("td")?.attribute("class", status(child, tally))?;
        if child.useful() {
            out.start("a")?
                .attribute("href", level.link(child))?
                .text(child.display(run.task))?
                .end()?;
        } else {
            out.text(child.display(run.task))?;
        }
        out.end()?.start("td")?.attribute("class", "path")?;
        if !differ {
            out.attribute("hidden", "")?;
        }
        out.text(child.name(run.task))?.end()?;
        [tally.tests(), tally.failed(), tally.skipped()]
            .into_iter()
            .try_for_each(|count| out.element("td", count).map(drop))?;
        out.start("td")?
            .attribute("data-sort-value", tally.millis())?
            .text(terse(tally.millis()))?
            .end()?;
        let sort = (tally.tests() > 0).then(|| (tally.tests() - tally.failed()) * 100 / tally.tests());
        out.start("td")?.attribute("class", status(child, tally))?;
        out.attribute(
            "data-sort-value",
            sort.map_or(-1, |rate| i64::try_from(rate).unwrap_or_default()),
        )?;
        out.text(rate(tally))?.end()?.end().map(drop)
    })?;
    out.end()?.end().map(drop)
}

pub fn status(level: Level<'_, '_>, tally: Tally) -> &'static str {
    match level {
        Level::Test(case) => match case.outcome() {
            Outcome::Passed => SUCCESS,
            Outcome::Skipped => SKIPPED,
            Outcome::Failed(_) => FAILURES,
        },
        Level::Root | Level::Class(_) if tally.failed() > 0 => FAILURES,
        Level::Root | Level::Class(_) if tally.skipped() > 0 => SKIPPED,
        Level::Root | Level::Class(_) => SUCCESS,
    }
}

pub fn rate(tally: Tally) -> impl Display {
    fmt::from_fn(move |f| match tally.tests() {
        0 => f.write_str("-"),
        tests => write!(f, "{}%", (tests - tally.failed()) * 100 / tests),
    })
}
