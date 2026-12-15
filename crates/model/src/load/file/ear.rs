use std::collections::BTreeMap;

use raddle_copy::LIB_DIRECTORY;

use super::{
    FileNotation, Name, SpecFile, Task, TaskFile, TaskType,
    config::{
        APP_DIRECTORY, COMPILE_JAVA_TASK, DEPLOY_CONFIGURATION, EAR_TASK, EARLIB_CONFIGURATION, PROCESS_RESOURCES_TASK,
        RUNTIME_CLASSPATH,
    },
};

impl TaskFile {
    pub(crate) fn ear_conventions(
        tasks: &mut BTreeMap<Name<Task>, Self>,
        (project, description): (&str, Option<&str>),
        java: bool,
    ) {
        tasks
            .iter_mut()
            .filter(|(_, task)| task.task_type == Some(TaskType::Ear))
            .for_each(|(name, task)| {
                let named = (name.as_str() == EAR_TASK).then_some((Some(project), description));
                task.ear(named.unwrap_or_default(), java);
            });
        let resources = tasks
            .get(EAR_TASK)
            .and_then(|ear| ear.app_directory.as_deref())
            .filter(|_| java);
        let resources = resources.map(|directory| FileNotation::Pattern(directory.to_owned()));
        if let Some(resources) = resources
            && let Some(process) = tasks.get_mut(PROCESS_RESOURCES_TASK)
        {
            process.from.get_or_insert_default().push(resources);
        }
    }

    fn ear(&mut self, named: (Option<&str>, Option<&str>), java: bool) {
        let application = self.app_directory.get_or_insert_with(|| APP_DIRECTORY.to_owned());
        let application = (!java).then(|| FileNotation::Pattern(application.as_str().to_owned()));
        let outputs = [COMPILE_JAVA_TASK, PROCESS_RESOURCES_TASK].into_iter().filter(|_| java);
        let deployed = [FileNotation::configuration(DEPLOY_CONFIGURATION)];
        let prefix = application
            .into_iter()
            .chain(deployed)
            .chain(outputs.map(FileNotation::outputs));
        self.from = Some(prefix.chain(self.from.take().into_iter().flatten()).collect());
        if java {
            self.inputs.push(FileNotation::configuration(RUNTIME_CLASSPATH));
        }
        let libraries = vec![FileNotation::excluding(EARLIB_CONFIGURATION, DEPLOY_CONFIGURATION)];
        let libraries = SpecFile::new(None, libraries, Vec::new(), None);
        self.lib.get_or_insert_default().insert(0, libraries);
        let library = self.lib_dir_name.as_deref().unwrap_or(LIB_DIRECTORY);
        let descriptor = self.deployment_descriptor.take().unwrap_or_default();
        self.deployment_descriptor = Some(descriptor.conventional(named, library));
    }
}
