use std::collections::BTreeMap;

use raddle_copy::{Installation, Permissions};

use super::{
    FileNotation, LoadError, LoadErrorKind, Name, SpecFile, Task, TaskFile,
    config::{
        APPLICATION_DISTRIBUTION, DISTRIBUTION_SOURCE, DIST_TAR_TASK, DIST_ZIP_TASK, EXECUTABLE_PERMISSIONS,
        INSTALL_DIRECTORY, INSTALL_TASK, JAR_TASK, LIB_DIRECTORY, MAIN_DISTRIBUTION, RUNTIME_CLASSPATH,
        START_SCRIPTS_TASK,
    },
};

pub fn distribute(
    tasks: &mut BTreeMap<Name<Task>, TaskFile>,
    base_name: &str,
    application: Option<(&str, &str)>,
) -> Result<(), LoadError> {
    if base_name.is_empty() {
        return Err(LoadErrorKind::EmptyDistributionBaseName(MAIN_DISTRIBUTION).into());
    }
    let executable_dir = application.map(|(_, executable_dir)| executable_dir);
    [DIST_ZIP_TASK, DIST_TAR_TASK].iter().for_each(|&name| {
        if let Some(task) = tasks.get_mut(name) {
            task.bundle(base_name, contents(executable_dir));
        }
    });
    if let Some(task) = tasks.get_mut(INSTALL_TASK) {
        let installation = application
            .map(|(application, executable_dir)| Installation::new(application.to_owned(), executable_dir.to_owned()));
        task.install(base_name, contents(executable_dir), installation);
    }
    Ok(())
}

impl TaskFile {
    fn bundle(&mut self, base_name: &str, contents: SpecFile) {
        self.archive_base_name.get_or_insert_with(|| base_name.to_owned());
        self.with.get_or_insert_default().insert(0, SpecFile::archived(contents));
    }

    fn install(&mut self, base_name: &str, contents: SpecFile, installation: Option<Installation>) {
        self.into.get_or_insert_with(|| format!("{INSTALL_DIRECTORY}/{base_name}"));
        self.with.get_or_insert_default().insert(0, contents);
        self.installation = installation;
    }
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
