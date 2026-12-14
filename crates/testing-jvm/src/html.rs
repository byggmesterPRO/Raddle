use std::{
    fmt::{self, Display},
    io::{self, Write},
};

use super::{
    results::{Results, Tally},
    xml::{seconds, text},
};

pub fn index(out: &mut impl Write, results: &Results<'_>) -> io::Result<()> {
    let tally = results.tally();
    writeln!(out, "<!DOCTYPE html>\n<html>\n<head>")?;
    writeln!(
        out,
        r#"<meta http-equiv="Content-Type" content="text/html; charset=utf-8"/>"#
    )?;
    writeln!(out, "<title>Test results - Test Summary</title>\n</head>\n<body>")?;
    writeln!(
        out,
        "<div id=\"content\">\n<h1>Test Summary</h1>\n<div id=\"summary\">\n<table>\n<tr>"
    )?;
    [
        ("tests", tally.tests()),
        ("failures", tally.failed()),
        ("skipped", tally.skipped()),
    ]
    .into_iter()
    .try_for_each(|(name, count)| {
        writeln!(
            out,
            r#"<td><div class="infoBox" id="{name}"><div class="counter">{count}</div><p>{name}</p></div></td>"#
        )
    })?;
    writeln!(
        out,
        r#"<td><div class="infoBox" id="duration"><div class="counter">{}s</div><p>duration</p></div></td>"#,
        seconds(tally.millis())
    )?;
    writeln!(
        out,
        r#"<td><div class="infoBox {}" id="successRate"><div class="percent">{}</div><p>successful</p></div></td>"#,
        status(tally),
        rate(tally)
    )?;
    writeln!(out, "</tr>\n</table>\n</div>\n<h2>Classes</h2>\n<table>")?;
    writeln!(
        out,
        "<thead>\n<tr>\n<th>Class</th>\n<th>Tests</th>\n<th>Failures</th>\n<th>Skipped</th>\n<th>Duration</th>\n<th>Success rate</th>\n</tr>\n</thead>\n<tbody>"
    )?;
    results.classes().try_for_each(|first| {
        let tally = Tally::of(first.class_cases());
        write!(out, "<tr>\n<td class=\"{}\">", status(tally))?;
        first.class().chars().try_for_each(|character| text(out, character))?;
        writeln!(
            out,
            "</td>\n<td>{}</td>\n<td>{}</td>\n<td>{}</td>\n<td>{}s</td>\n<td class=\"{}\">{}</td>\n</tr>",
            tally.tests(),
            tally.failed(),
            tally.skipped(),
            seconds(tally.millis()),
            status(tally),
            rate(tally)
        )
    })?;
    writeln!(out, "</tbody>\n</table>\n</div>\n</body>\n</html>")
}

const fn status(tally: Tally) -> &'static str {
    if tally.failed() > 0 {
        "failures"
    } else if tally.skipped() > 0 {
        "skipped"
    } else {
        "success"
    }
}

fn rate(tally: Tally) -> impl Display {
    fmt::from_fn(move |f| match tally.tests().saturating_sub(tally.skipped()) {
        0 => f.write_str("-"),
        run => write!(f, "{}%", run.saturating_sub(tally.failed()) * 100 / run),
    })
}
