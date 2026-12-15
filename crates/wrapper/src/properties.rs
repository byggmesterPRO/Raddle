use std::{
    collections::HashMap,
    fmt::{self, Write},
    fs::File,
    io::BufReader,
    mem,
    path::Path,
};

use java_properties::PropertiesError;

use super::{
    config::{BOOLEANS, ESCAPES, KEY_SEPARATOR, LEADING_SPACE, LINE_SEPARATOR, PATH_BASES, PRINTABLE, UNICODE_ESCAPE},
    error::WrapperError,
};

pub struct Existing<'f> {
    values: HashMap<String, String>,
    file: &'f Path,
}

impl<'f> Existing<'f> {
    pub fn read(file: &'f Path) -> Result<Self, WrapperError> {
        let values = if file.is_file() {
            File::open(file)
                .map_err(PropertiesError::from)
                .and_then(|opened| java_properties::read(BufReader::new(opened)))
                .map_err(|source| WrapperError::Read {
                    path: file.to_path_buf(),
                    source,
                })?
        } else {
            HashMap::new()
        };
        Ok(Self { values, file })
    }

    pub fn get(&self, property: &str) -> Option<&str> {
        self.values.get(property).map(String::as_str)
    }

    pub fn base(&self, property: &'static str, default: &'static str) -> Result<&'static str, WrapperError> {
        self.parsed(property, default, |value| {
            PATH_BASES.into_iter().find(|base| base.eq_ignore_ascii_case(value))
        })
    }

    pub fn number(&self, property: &'static str, default: i32) -> Result<i32, WrapperError> {
        self.parsed(property, default, |value| value.parse().ok())
    }

    pub fn boolean(&self, property: &'static str, default: bool) -> Result<bool, WrapperError> {
        self.parsed(property, default, |value| {
            BOOLEANS
                .into_iter()
                .find(|(text, _)| text.eq_ignore_ascii_case(value))
                .map(|(_, flag)| flag)
        })
    }

    fn parsed<T>(
        &self,
        property: &'static str,
        default: T,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<T, WrapperError> {
        self.get(property).map_or(Ok(default), |value| {
            parse(value).ok_or_else(|| WrapperError::Property {
                value: value.to_owned(),
                property,
                file: self.file.to_path_buf(),
            })
        })
    }
}

struct Escaped<'w, W> {
    out: &'w mut W,
    first: bool,
}

impl<W: Write> Write for Escaped<'_, W> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.chars()
            .try_for_each(|character| escape(&mut *self.out, mem::replace(&mut self.first, false), character))
    }
}

pub fn entry(out: &mut impl Write, key: &str, value: impl fmt::Display) -> fmt::Result {
    write!(out, "{key}{KEY_SEPARATOR}")?;
    write!(Escaped { out, first: true }, "{value}")?;
    out.write_char(LINE_SEPARATOR)
}

fn escape(out: &mut impl Write, first: bool, character: char) -> fmt::Result {
    match ESCAPES.iter().find(|(special, _)| *special == character) {
        Some((_, escaped)) => out.write_str(escaped),
        None if first && character == LEADING_SPACE.0 => out.write_str(LEADING_SPACE.1),
        None if PRINTABLE.contains(&character) => out.write_char(character),
        None => character
            .encode_utf16(&mut [0; 2])
            .iter()
            .try_for_each(|unit| write!(out, "{UNICODE_ESCAPE}{unit:04X}")),
    }
}
