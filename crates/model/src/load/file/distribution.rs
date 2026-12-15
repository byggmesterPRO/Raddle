use std::collections::BTreeMap;

use raddle_copy::{LIB_DIRECTORY, Permissions};

use super::{
    FileNotation, LoadError, LoadErrorKind, Name, SpecFile, Task, TaskFile,
    config::{
        APPLICATION_DISTRIBUTION, DIST_TAR_TASK, DIST_ZIP_TASK, DISTRIBUTION_SOURCE, EXECUTABLE_PERMISSIONS,
        INSTALL_DIRECTORY, INSTALL_TASK, JAR_TASK, MAIN_DISTRIBUTION, RUNTIME_CLASSPATH, START_SCRIPTS_TASK,
    },
};

impl TaskFile {
    fn distributed(&mut self, base_name: &str, contents: SpecFile) {
        self.archive_base_name.get_or_insert_with(|| base_name.to_owned());
        self.with
            .get_or_insert_default()
            .insert(0, SpecFile::archived(contents));
    }

    fn installed(&mut self, into: impl FnOnce() -> String, contents: SpecFile) {
        self.into.get_or_insert_with(into);
        self.with.get_or_insert_default().insert(0, contents);
    }
}

pub fn distribute(
    tasks: &mut BTreeMap<Name<Task>, TaskFile>,
    base_name: &str,
    executable_dir: Option<&str>,
) -> Result<(), LoadError> {
    if base_name.is_empty() {
        return Err(LoadErrorKind::EmptyDistributionBaseName(MAIN_DISTRIBUTION).into());
    }
    [DIST_ZIP_TASK, DIST_TAR_TASK].iter().for_each(|&name| {
        if let Some(task) = tasks.get_mut(name) {
            task.distributed(base_name, contents(executable_dir));
        }
    });
    if let Some(task) = tasks.get_mut(INSTALL_TASK) {
        task.installed(|| format!("{INSTALL_DIRECTORY}/{base_name}"), contents(executable_dir));
    }
    Ok(())
}

fn contents(executable_dir: Option<&str>) -> SpecFile {
    let application = executable_dir.map_or_else(Vec::new, |executable_dir| {
        vec![SpecFile::new(
            None,
            vec![FileNotation::Pattern(APPLICATION_DISTRIBUTION.to_owned())],
            vec![
                SpecFile::new(
                    Some(LIB_DIRECTORY),
                    vec![
                        FileNotation::outputs(JAR_TASK),
                        FileNotation::configuration(RUNTIME_CLASSPATH),
                    ],
                    Vec::new(),
                    None,
                ),
                SpecFile::new(
                    Some(executable_dir),
                    vec![FileNotation::outputs(START_SCRIPTS_TASK)],
                    Vec::new(),
                    Some(Permissions::new(EXECUTABLE_PERMISSIONS)),
                ),
            ],
            None,
        )]
    });
    SpecFile::new(
        None,
        vec![FileNotation::Pattern(DISTRIBUTION_SOURCE.to_owned())],
        application,
        None,
    )
}
