use std::{io, path::PathBuf};

use walkdir::WalkDir;

use super::{
    config::{CLASS_EXTENSION, MODULE_INFO, NESTED_SEPARATOR, PACKAGE_SEPARATOR},
    filter::Filter,
};

pub fn classes(
    dirs: &[PathBuf],
    filter: Filter<'_>,
    mut selected: impl FnMut(&str) -> io::Result<()>,
) -> io::Result<usize> {
    let mut name = String::new();
    dirs.iter().filter(|dir| dir.is_dir()).try_fold(0, |count, dir| {
        WalkDir::new(dir)
            .sort_by_file_name()
            .into_iter()
            .try_fold(count, |count, entry| {
                let entry = entry?;
                let file = entry.file_name().to_string_lossy();
                if !entry.file_type().is_file() || !file.ends_with(CLASS_EXTENSION) || file == MODULE_INFO {
                    return Ok(count);
                }
                name.clear();
                entry
                    .path()
                    .strip_prefix(dir)
                    .unwrap_or_else(|_| entry.path())
                    .components()
                    .for_each(|component| {
                        if !name.is_empty() {
                            name.push(PACKAGE_SEPARATOR);
                        }
                        name.push_str(&component.as_os_str().to_string_lossy());
                    });
                name.truncate(name.len() - CLASS_EXTENSION.len());
                if anonymous(&name) || !filter.may_include(&name) {
                    return Ok(count);
                }
                selected(&name).map(|()| count + 1)
            })
    })
}

fn anonymous(class: &str) -> bool {
    class
        .rsplit_once(NESTED_SEPARATOR)
        .is_some_and(|(_, suffix)| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()))
}
