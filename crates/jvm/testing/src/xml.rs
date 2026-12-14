use std::{
    fmt::{self, Display},
    io::{self, Write},
    time::{SystemTime, UNIX_EPOCH},
};

use humantime::{format_rfc3339_millis, format_rfc3339_seconds};

use super::{
    config::{LINE_SEPARATOR, XML_INDENT},
    results::{Case, Outcome, Output, Tally},
};

pub fn suite(out: &mut impl Write, first: Case<'_, '_>, started: SystemTime) -> io::Result<()> {
    let tally = Tally::of(first.class_cases());
    write!(
        out,
        r#"<?xml version="1.0" encoding="UTF-8"?>{LINE_SEPARATOR}<testsuite"#
    )?;
    attribute(out, "name", first.class())?;
    write!(
        out,
        r#" tests="{}" skipped="{}" failures="{}" errors="0" timestamp="{}""#,
        tally.tests(),
        tally.skipped(),
        tally.failed(),
        timestamp(started)
    )?;
    attribute(out, "hostname", first.host())?;
    write!(
        out,
        r#" time="{}">{LINE_SEPARATOR}{XML_INDENT}<properties/>"#,
        seconds(tally.millis())
    )?;
    first.class_cases().try_for_each(|case| testcase(out, case))?;
    [Output::Out, Output::Err].into_iter().try_for_each(|stream| {
        let tag = stream.tag();
        write!(out, "{LINE_SEPARATOR}{XML_INDENT}<{tag}>")?;
        let mut cdata = Cdata::open(out)?;
        first
            .class_cases()
            .flat_map(|case| case.output(stream))
            .try_for_each(|text| cdata.write(out, text))?;
        write!(out, "]]></{tag}>")
    })?;
    write!(out, "{LINE_SEPARATOR}</testsuite>{LINE_SEPARATOR}")
}

fn testcase(out: &mut impl Write, case: Case<'_, '_>) -> io::Result<()> {
    write!(out, "{LINE_SEPARATOR}{XML_INDENT}<testcase")?;
    attribute(out, "name", case.name())?;
    attribute(out, "classname", case.class())?;
    write!(out, r#" time="{}""#, seconds(case.millis()))?;
    match case.outcome() {
        Outcome::Passed => out.write_all(b"/>"),
        Outcome::Skipped => write!(
            out,
            ">{LINE_SEPARATOR}{XML_INDENT}{XML_INDENT}<skipped/>{LINE_SEPARATOR}{XML_INDENT}</testcase>"
        ),
        Outcome::Failed(failure) => {
            write!(out, ">{LINE_SEPARATOR}{XML_INDENT}{XML_INDENT}<failure")?;
            attribute(out, "message", failure.message())?;
            attribute(out, "type", failure.kind())?;
            out.write_all(b">")?;
            failure.trace().chars().try_for_each(|character| text(out, character))?;
            write!(out, "</failure>{LINE_SEPARATOR}{XML_INDENT}</testcase>")
        }
    }
}

pub fn attribute(out: &mut impl Write, name: &str, value: impl Display) -> io::Result<()> {
    write!(out, r#" {name}=""#)?;
    let mut escaped = Escaped {
        out: &mut *out,
        result: Ok(()),
    };
    fmt::write(&mut escaped, format_args!("{value}")).or(escaped.result)?;
    out.write_all(b"\"")
}

pub fn text(out: &mut impl Write, character: char) -> io::Result<()> {
    match character {
        '<' => out.write_all(b"&lt;"),
        '>' => out.write_all(b"&gt;"),
        '&' => out.write_all(b"&amp;"),
        '"' => out.write_all(b"&quot;"),
        character => safe(out, character),
    }
}

fn safe(out: &mut impl Write, character: char) -> io::Result<()> {
    if !legal(character) {
        out.write_all(b"?")
    } else if restricted(character) {
        write!(out, "&#x{:x};", u32::from(character))
    } else {
        write!(out, "{character}")
    }
}

const fn legal(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
    )
}

const fn restricted(character: char) -> bool {
    matches!(character, '\u{7F}'..='\u{84}' | '\u{86}'..='\u{9F}' | '\u{10000}'..='\u{10FFFF}')
}

struct Escaped<'w, W> {
    out: &'w mut W,
    result: io::Result<()>,
}

impl<W: Write> fmt::Write for Escaped<'_, W> {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        self.result = part.chars().try_for_each(|character| match character {
            '\t' => self.out.write_all(b"&#9;"),
            '\n' => self.out.write_all(b"&#10;"),
            '\r' => self.out.write_all(b"&#13;"),
            character => text(self.out, character),
        });
        if self.result.is_ok() { Ok(()) } else { Err(fmt::Error) }
    }
}

struct Cdata {
    brackets: usize,
}

impl Cdata {
    fn open(out: &mut impl Write) -> io::Result<Self> {
        out.write_all(b"<![CDATA[").map(|()| Self { brackets: 0 })
    }

    fn write(&mut self, out: &mut impl Write, text: &str) -> io::Result<()> {
        text.chars().try_for_each(|character| {
            let closing = character == '>' && self.brackets >= 2;
            self.brackets = match character {
                ']' => self.brackets + 1,
                '>' if !closing => self.brackets,
                _ => 0,
            };
            if closing {
                out.write_all(b"]]><![CDATA[>")
            } else if !legal(character) {
                out.write_all(b"?")
            } else if restricted(character) {
                write!(out, "]]>&#x{:x};<![CDATA[", u32::from(character))
            } else {
                write!(out, "{character}")
            }
        })
    }
}

fn timestamp(started: SystemTime) -> impl Display {
    let whole = started
        .duration_since(UNIX_EPOCH)
        .is_ok_and(|elapsed| elapsed.subsec_millis() == 0);
    fmt::from_fn(move |f| {
        if whole {
            format_rfc3339_seconds(started).fmt(f)
        } else {
            format_rfc3339_millis(started).fmt(f)
        }
    })
}

pub fn seconds(millis: u64) -> impl Display {
    fmt::from_fn(move |f| {
        let (whole, fraction) = (millis / 1000, millis % 1000);
        if fraction == 0 {
            return write!(f, "{whole}.0");
        }
        let (digits, width) = if fraction % 100 == 0 {
            (fraction / 100, 1)
        } else if fraction % 10 == 0 {
            (fraction / 10, 2)
        } else {
            (fraction, 3)
        };
        write!(f, "{whole}.{digits:0width$}")
    })
}
