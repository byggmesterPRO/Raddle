use std::{
    fmt::{self, Write},
    fs,
    io::{self, ErrorKind},
    iter,
    path::{Path, PathBuf},
};

use raddle_deps::Session;
use raddle_model::{Build, Development};

use super::{
    ActionError,
    config::{
        CLASSPATH_SEPARATOR, IMPLEMENTATION_CLASS, IMPLEMENTATION_CLASSPATH, METADATA_FILE, PROPERTIES_SUFFIX,
        PROPERTY_ESCAPES, PROPERTY_LEADING_SPACE, PROPERTY_PRINTABLE_LAST, PROPERTY_SEPARATOR, PROPERTY_SPACE,
        UNIX_NEWLINE, UNIX_SEPARATOR, WINDOWS_SEPARATOR,
    },
    created, entries, fingerprint,
};

pub fn run(context: (&Build, &Session), dir: &Path, development: &Development) -> Result<bool, ActionError> {
    let mut text = String::new();
    match development {
        Development::Descriptors(descriptors, output) => {
            let output = emptied(dir.join(output.as_ref()))?;
            descriptors.iter().try_for_each(|descriptor| {
                let (id, implementation_class) = descriptor.parts();
                let mut path = output.join(id);
                path.as_mut_os_string().push(PROPERTIES_SUFFIX);
                store(path, &mut text, |text| {
                    property(text, IMPLEMENTATION_CLASS, |text| {
                        escaped(text, implementation_class.chars(), true)
                    })
                })
            })?;
        }
        Development::Metadata(classpath, output) => {
            let classpath = entries(fingerprint::roots(context, dir, classpath)?)?;
            let output = created(dir.join(output.as_ref()))?;
            store(output.join(METADATA_FILE), &mut text, |text| {
                if classpath.is_empty() {
                    return Ok(());
                }
                property(text, IMPLEMENTATION_CLASSPATH, |text| {
                    classpath.iter().enumerate().try_for_each(|(index, path)| {
                        if index > 0 {
                            escaped(text, iter::once(CLASSPATH_SEPARATOR), false)?;
                        }
                        let path = path.to_string_lossy();
                        escaped(text, path.chars().map(slashed), index == 0)
                    })
                })
            })?;
        }
    }
    Ok(true)
}

fn emptied(directory: PathBuf) -> Result<PathBuf, ActionError> {
    match fs::remove_dir_all(&directory) {
        Err(source) if source.kind() != ErrorKind::NotFound => Err(ActionError::Delete {
            path: directory,
            source,
        }),
        Ok(()) | Err(_) => created(directory),
    }
}

fn store(path: PathBuf, text: &mut String, render: impl FnOnce(&mut String) -> fmt::Result) -> Result<(), ActionError> {
    text.clear();
    render(text)
        .map_err(io::Error::other)
        .and_then(|()| fs::write(&path, text.as_bytes()))
        .map_err(|source| ActionError::Write { path, source })
}

fn property(text: &mut String, key: &str, value: impl FnOnce(&mut String) -> fmt::Result) -> fmt::Result {
    write!(text, "{key}{PROPERTY_SEPARATOR}")?;
    value(text)?;
    text.write_str(UNIX_NEWLINE)
}

fn escaped(text: &mut String, value: impl Iterator<Item = char>, leading: bool) -> fmt::Result {
    value.enumerate().try_for_each(|(index, character)| {
        let named = PROPERTY_ESCAPES.iter().find(|&&(known, _)| known == character);
        match (named, character) {
            (Some((_, escape)), _) => text.write_str(escape),
            (None, PROPERTY_SPACE) if leading && index == 0 => text.write_str(PROPERTY_LEADING_SPACE),
            (None, PROPERTY_SPACE..=PROPERTY_PRINTABLE_LAST) => text.write_char(character),
            (None, _) => character
                .encode_utf16(&mut [0; 2])
                .iter()
                .try_for_each(|unit| write!(text, "\\u{unit:04X}")),
        }
    })
}

const fn slashed(character: char) -> char {
    if character == WINDOWS_SEPARATOR {
        UNIX_SEPARATOR
    } else {
        character
    }
}
