use std::fmt::{self, Display, Formatter, Write};

use super::config::{
    ALTERNATIVE, ANY_METHOD, CLASS_DOT, CLASS_WILDCARD, COMMAND_LINE_REASON, ESCAPE, EXCLUDED, GROUP, GROUP_END,
    INCLUDE_REASON, INCLUDED, LOOKAHEAD_END, METHOD_DOT, METHOD_WILDCARD, NESTED_CLASSES, NESTED_SEPARATOR,
    PACKAGE_SEPARATOR, PARAMETERS, REGEX_END, REGEX_START, SIMPLE_NAME, WILDCARD,
};

#[derive(Debug, Clone, Copy)]
pub struct Filter<'a> {
    includes: &'a [String],
    excludes: &'a [String],
    command_line: &'a [&'a str],
}

impl<'a> Filter<'a> {
    #[must_use]
    pub const fn new((includes, excludes): (&'a [String], &'a [String]), command_line: &'a [&'a str]) -> Self {
        Self {
            includes,
            excludes,
            command_line,
        }
    }

    pub(crate) fn may_include(self, class: &str) -> bool {
        may_include(self.includes, class) && may_include(self.command_line, class)
    }

    pub(crate) const fn unfiltered(self) -> bool {
        self.includes.is_empty() && self.command_line.is_empty() && self.excludes.is_empty()
    }

    pub(crate) fn methods(self) -> Option<impl Display + 'a> {
        (!self.unfiltered()).then_some(Methods(self))
    }

    pub(crate) fn reasons(self) -> impl Display + 'a {
        fmt::from_fn(move |f| {
            if !self.includes.is_empty() {
                write!(f, "{}{INCLUDE_REASON}", Listed(self.includes))?;
            }
            if !self.command_line.is_empty() {
                let separator = if self.includes.is_empty() { "" } else { " " };
                write!(f, "{separator}{}{COMMAND_LINE_REASON}", Listed(self.command_line))?;
            }
            Ok(())
        })
    }
}

struct Listed<'p, P>(&'p [P]);

impl<P: AsRef<str>> Display for Listed<'_, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_char('[')?;
        self.0.iter().enumerate().try_for_each(|(index, pattern)| {
            if index > 0 {
                f.write_str(", ")?;
            }
            f.write_str(pattern.as_ref())
        })?;
        f.write_char(']')
    }
}

fn may_include(patterns: &[impl AsRef<str>], class: &str) -> bool {
    patterns.is_empty()
        || patterns
            .iter()
            .any(|pattern| Pattern(pattern.as_ref()).may_include(class))
}

struct Methods<'a>(Filter<'a>);

impl Display for Methods<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Filter {
            includes,
            excludes,
            command_line,
        } = self.0;
        f.write_char(REGEX_START)?;
        alternatives(f, INCLUDED, includes, true)?;
        alternatives(f, INCLUDED, command_line, true)?;
        alternatives(f, EXCLUDED, excludes, false)?;
        f.write_str(REGEX_END)
    }
}

fn alternatives(f: &mut Formatter<'_>, open: &str, patterns: &[impl AsRef<str>], nested: bool) -> fmt::Result {
    if patterns.is_empty() {
        return Ok(());
    }
    write!(f, "{open}{GROUP}")?;
    patterns.iter().enumerate().try_for_each(|(index, pattern)| {
        if index > 0 {
            f.write_char(ALTERNATIVE)?;
        }
        Pattern(pattern.as_ref()).regex(f, nested)
    })?;
    f.write_str(LOOKAHEAD_END)
}

#[derive(Clone, Copy)]
struct Pattern<'p>(&'p str);

impl<'p> Pattern<'p> {
    fn simple(self) -> bool {
        self.0.starts_with(char::is_uppercase)
    }

    fn segments(self) -> impl Iterator<Item = &'p str> {
        let text = self.0;
        let wildcard = text.find(WILDCARD);
        let end = wildcard.unwrap_or(text.len());
        let split = wildcard.or_else(|| text.find(PARAMETERS)).unwrap_or(end);
        let start = text[..split].rfind(PACKAGE_SEPARATOR).map_or(0, |dot| dot + 1);
        let leading = start.checked_sub(1).map(|dot| text[..dot].split(PACKAGE_SEPARATOR));
        leading
            .into_iter()
            .flatten()
            .chain((end > 0).then(|| &text[start..end]))
    }

    fn may_include(self, class: &str) -> bool {
        let count = self.segments().count();
        if count == 0 {
            return true;
        }
        let target = if self.simple() { simple_name(class) } else { class };
        let length = target.split(PACKAGE_SEPARATOR).count();
        if length + 1 < count {
            return false;
        }
        let wildcard = self.0.contains(WILDCARD);
        target
            .split(PACKAGE_SEPARATOR)
            .zip(self.segments())
            .enumerate()
            .find_map(|(index, (name, segment))| {
                let penultimate = index + 2 == count && index + 1 == length && enclosed(name, segment);
                let last = index + 1 == count && (enclosed(name, segment) || (wildcard && name.starts_with(segment)));
                if penultimate || last {
                    Some(true)
                } else {
                    (name != segment).then_some(false)
                }
            })
            .unwrap_or(false)
    }

    fn regex(self, f: &mut Formatter<'_>, nested: bool) -> fmt::Result {
        if self.simple() {
            f.write_str(SIMPLE_NAME)?;
        }
        f.write_str(GROUP)?;
        self.quoted(f, CLASS_WILDCARD, CLASS_DOT)?;
        if nested {
            f.write_str(NESTED_CLASSES)?;
        }
        write!(f, "{ANY_METHOD}{ALTERNATIVE}")?;
        self.quoted(f, METHOD_WILDCARD, METHOD_DOT)?;
        f.write_char(GROUP_END)
    }

    fn quoted(self, f: &mut Formatter<'_>, wildcard: &str, dot: &str) -> fmt::Result {
        self.0.chars().try_for_each(|character| match character {
            WILDCARD => f.write_str(wildcard),
            PACKAGE_SEPARATOR => f.write_str(dot),
            character if character.is_alphanumeric() || character == '_' => f.write_char(character),
            character => write!(f, "{ESCAPE}{character}"),
        })
    }
}

fn simple_name(class: &str) -> &str {
    class
        .rsplit_once(PACKAGE_SEPARATOR)
        .map(|(_, simple)| simple)
        .filter(|simple| !simple.is_empty())
        .unwrap_or(class)
}

fn enclosed(name: &str, segment: &str) -> bool {
    name == segment
        || segment
            .split_once(NESTED_SEPARATOR)
            .is_some_and(|(outer, _)| name == outer)
}
