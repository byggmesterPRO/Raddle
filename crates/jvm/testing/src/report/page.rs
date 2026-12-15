use std::{
    fmt::{self, Display},
    io::{self, Write},
};

use super::{
    Level, Page, Run,
    config::{ALL_RESULTS, BASE_STYLE, GENERATOR, GENERATOR_LINK, SCRIPT, STYLE, SUMMARY, TITLE_PREFIX},
    date,
    results::{Case, Outcome, Output},
    table::{children, rate, status},
    tabs, terse,
};

pub fn render<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let prefix = level.prefix();
    out.start("html")?.start("head")?;
    meta(out, "Content-Type", "text/html; charset=utf-8")?;
    meta(out, "x-ua-compatible", "IE=edge")?;
    if level.is_root() {
        out.element("title", format_args!("{TITLE_PREFIX}{ALL_RESULTS}"))?;
    } else {
        out.element("title", format_args!("{TITLE_PREFIX}{}", level.name(run.task)))?;
    }
    [BASE_STYLE.0, STYLE.0].into_iter().try_for_each(|style| {
        out.start("link")?
            .attribute("href", format_args!("{prefix}{style}"))?
            .attribute("rel", "stylesheet")?
            .attribute("type", "text/css")?
            .end()
            .map(drop)
    })?;
    out.start("script")?
        .attribute("src", format_args!("{prefix}{}", SCRIPT.0))?
        .attribute("type", "text/javascript")?
        .text("")?
        .end()?
        .end()?;
    out.start("body")?.start("div")?.attribute("id", "content")?;
    if level.is_root() {
        out.element("h1", ALL_RESULTS)?;
    }
    breadcrumbs(out, level, run)?;
    let tally = level.tally(run.results);
    let state = if tally.failed() > 0 {
        "failureGroup"
    } else if tally.skipped() == tally.tests() {
        "skippedGroup"
    } else {
        "successGroup"
    };
    let root = Level::Root.name(run.task);
    tabs(out, [(&root, state)].into_iter(), |out, _| {
        out.element("h1", level.display(run.task))?;
        details(out, level, run)
    })?;
    footer(out, run)?.end()?.end()?.end().map(drop)
}

fn meta<W: Write>(out: Page<'_, W>, kind: &str, content: &str) -> io::Result<()> {
    out.start("meta")?
        .attribute("http-equiv", kind)?
        .attribute("content", content)?
        .end()
        .map(drop)
}

fn breadcrumbs<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let ancestors = match level {
        Level::Root => return Ok(()),
        Level::Class(_) => [Some(Level::Root), None],
        Level::Test(case) => [Some(Level::Root), Some(Level::Class(case))],
    };
    out.start("div")?.attribute("class", "breadcrumbs")?;
    ancestors.into_iter().flatten().try_for_each(|ancestor| {
        out.start("a")?
            .attribute("class", "breadcrumb")?
            .attribute("href", level.link(ancestor))?;
        if ancestor.is_root() {
            out.text("all")?;
        } else {
            out.text(ancestor.name(run.task))?;
        }
        out.end()?.text(" > ").map(drop)
    })?;
    out.start("span")?
        .attribute("class", "breadcrumb")?
        .text(level.name(run.task))?
        .end()?
        .end()
        .map(drop)
}

fn details<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let streams = [
        (Output::Out, "standard output", "stdout"),
        (Output::Err, "error output", "stderr"),
    ];
    let present = streams.map(|(stream, ..)| {
        level
            .cases(run.results)
            .any(|case| case.output(stream).next().is_some())
    });
    let titles = [
        Some(SUMMARY),
        present[0].then_some(streams[0].1),
        present[1].then_some(streams[1].1),
    ];
    tabs(
        out,
        titles.into_iter().flatten().map(|title| (title, "")),
        |out, title| {
            let Some((stream, _, kind)) = streams.into_iter().find(|(_, name, _)| *name == title) else {
                return summary(out, level, run);
            };
            code(out, (kind, level, run.task), |out| {
                level
                    .cases(run.results)
                    .flat_map(|case| case.output(stream))
                    .try_for_each(|text| out.text(text)?.text("\n").map(drop))
            })
        },
    )
}

fn code<W: Write>(
    out: Page<'_, W>,
    (kind, level, task): (&str, Level<'_, '_>, &dyn Display),
    body: impl FnOnce(Page<'_, W>) -> io::Result<()>,
) -> io::Result<()> {
    let id = fmt::from_fn(|f| write!(f, "root-0-test-{kind}-{}", level.name(task)));
    out.start("span")?.attribute("class", "code")?;
    out.start("div")?.attribute("class", "clipboard-copy-btn-container")?;
    out.start("button")?
        .attribute("class", "clipboard-copy-btn")?
        .attribute("aria-label", "Copy to clipboard")?
        .attribute("data-copy-element-id", &id)?
        .text("Copy")?
        .end()?
        .end()?;
    out.start("pre")?.attribute("id", &id)?;
    body(out)?;
    out.end()?.end().map(drop)
}

fn summary<W: Write>(out: Page<'_, W>, level: Level<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let tally = level.tally(run.results);
    out.start("div")?
        .start("div")?
        .attribute("class", "summary")?
        .start("table")?
        .start("tr")?
        .start("td")?;
    out.start("div")?
        .attribute("class", "summaryGroup")?
        .start("table")?
        .start("tr")?;
    let counters = [
        (tally.tests(), "tests"),
        (tally.failed(), "failures"),
        (tally.skipped(), "skipped"),
    ];
    counters
        .into_iter()
        .try_for_each(|(count, name)| info(out, "infoBox", count, name))?;
    info(out, "infoBox duration", terse(tally.millis()), "duration")?;
    out.end()?.end()?.end()?.end()?.start("td")?;
    out.start("div")?
        .attribute("class", format_args!("infoBox {} successRate", status(level, tally)))?;
    out.start("div")?
        .attribute("class", "percent")?
        .text(rate(tally))?
        .end()?
        .element("p", "successful")?;
    out.end()?.end()?.end()?.end()?.end()?;
    match level {
        Level::Test(case) => failure(out, case, run),
        Level::Root | Level::Class(_) => children(out, level, run),
    }?;
    out.end().map(drop)
}

fn info<W: Write>(out: Page<'_, W>, class: &str, count: impl Display, name: &str) -> io::Result<()> {
    out.start("td")?.start("div")?.attribute("class", class)?;
    out.start("div")?
        .attribute("class", "counter")?
        .text(count)?
        .end()?
        .element("p", name)?;
    out.end()?.end().map(drop)
}

fn failure<W: Write>(out: Page<'_, W>, case: Case<'_, '_>, run: Run<'_, '_>) -> io::Result<()> {
    let Outcome::Failed(failed) = case.outcome() else {
        return Ok(());
    };
    out.start("div")?
        .attribute("class", "result-details")?
        .element("h3", "Failure details")?;
    code(out, ("failure", Level::Test(case), run.task), |out| {
        if failed.trace().is_empty() {
            out.text(failed.message())?.text("\n").map(drop)
        } else {
            out.text(failed.trace()).map(drop)
        }
    })?;
    out.end().map(drop)
}

fn footer<'m, W: Write>(out: Page<'m, W>, run: Run<'_, '_>) -> io::Result<Page<'m, W>> {
    out.start("div")?
        .attribute("id", "footer")?
        .start("p")?
        .start("div")?
        .start("label")?;
    out.attribute("class", "hidden")?
        .attribute("id", "label-for-line-wrapping-toggle")?;
    out.attribute("for", "line-wrapping-toggle")?.text("Wrap lines")?;
    out.start("input")?
        .attribute("id", "line-wrapping-toggle")?
        .attribute("type", "checkbox")?;
    out.attribute("autocomplete", "off")?
        .end()?
        .end()?
        .end()?
        .text("Generated by ")?;
    out.start("a")?
        .attribute("href", GENERATOR_LINK)?
        .text(GENERATOR)?
        .end()?;
    out.text(format_args!(" at {}", date(run.generated)))?.end()?.end()
}
