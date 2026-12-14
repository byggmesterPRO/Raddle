use std::fmt::{self, Display, Formatter, Write};

use raddle_deps::Escaped;

use super::config::INDENT;

fn indent(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    write!(f, "\n{:width$}", "", width = depth * INDENT)
}

fn open(f: &mut Formatter<'_>, depth: usize, name: &str) -> fmt::Result {
    indent(f, depth)?;
    write!(f, "<{name}>")
}

pub fn value(f: &mut Formatter<'_>, depth: usize, name: &str, value: impl Display) -> fmt::Result {
    open(f, depth, name)?;
    write!(f, "{value}</{name}>")
}

pub fn text(f: &mut Formatter<'_>, depth: usize, name: &str, text: &str) -> fmt::Result {
    value(f, depth, name, Escaped(text))
}

pub fn comment(f: &mut Formatter<'_>, depth: usize, content: &str) -> fmt::Result {
    indent(f, depth)?;
    write!(f, "<!-- {content} -->")
}

pub fn nested(
    f: &mut Formatter<'_>,
    depth: usize,
    name: &str,
    children: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
    open(f, depth, name)?;
    children(f)?;
    indent(f, depth)?;
    write!(f, "</{name}>")
}

struct Escaping<'f, 'g>(&'f mut Formatter<'g>);

impl Write for Escaping<'_, '_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.chars().try_for_each(|character| match character {
            '\t' | '\n' | '\r' => write!(self.0, "&#{};", u32::from(character)),
            _ => write!(self.0, "{}", Escaped(character.encode_utf8(&mut [0; 4]))),
        })
    }
}

pub fn start(f: &mut Formatter<'_>, depth: usize, name: &str) -> fmt::Result {
    indent(f, depth)?;
    write!(f, "<{name}")
}

pub fn attribute(f: &mut Formatter<'_>, name: &str, value: impl Display) -> fmt::Result {
    write!(f, " {name}=\"")?;
    write!(Escaping(f), "{value}")?;
    f.write_char('"')
}

pub fn end(f: &mut Formatter<'_>) -> fmt::Result {
    f.write_str("/>")
}

pub fn close(
    f: &mut Formatter<'_>,
    (depth, name): (usize, &str),
    children: Option<impl FnOnce(&mut Formatter<'_>) -> fmt::Result>,
) -> fmt::Result {
    let Some(children) = children else {
        return end(f);
    };
    f.write_char('>')?;
    children(f)?;
    indent(f, depth)?;
    write!(f, "</{name}>")
}
