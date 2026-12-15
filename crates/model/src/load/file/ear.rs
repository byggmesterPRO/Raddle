use std::collections::BTreeMap;

use raddle_copy::LIB_DIRECTORY;

use super::{
    FileNotation, Name, Task, TaskFile, TaskType,
    config::{
        APP_DIRECTORY, COMPILE_JAVA_TASK, DEPLOY_CONFIGURATION, EAR_TASK, EARLIB_CONFIGURATION, PROCESS_RESOURCES_TASK,
    },
};

pub fn ear_conventions(
    tasks: &mut BTreeMap<Name<Task>, TaskFile>,
    (project, description): (&str, Option<&str>),
    java: bool,
) {
    tasks
        .iter_mut()
        .filter(|(_, task)| task.task_type == Some(TaskType::Ear))
        .for_each(|(name, task)| {
            let application = task.app_directory.get_or_insert_with(|| APP_DIRECTORY.to_owned());
            let application = (!java).then(|| FileNotation::Pattern(application.as_str().to_owned()));
            let outputs = [COMPILE_JAVA_TASK, PROCESS_RESOURCES_TASK].into_iter().filter(|_| java);
            let deployed = [FileNotation::configuration(DEPLOY_CONFIGURATION)];
            let prefix = application
                .into_iter()
                .chain(deployed)
                .chain(outputs.map(FileNotation::outputs));
            task.from = Some(prefix.chain(task.from.take().into_iter().flatten()).collect());
            let libraries = FileNotation::excluding(EARLIB_CONFIGURATION, DEPLOY_CONFIGURATION);
            task.lib.get_or_insert_default().preceded(libraries);
            let named = (name.as_str() == EAR_TASK).then_some((Some(project), description));
            let library = task.lib_dir_name.as_deref().unwrap_or(LIB_DIRECTORY);
            let descriptor = task.deployment_descriptor.take().unwrap_or_default();
            task.deployment_descriptor = Some(descriptor.conventional(named.unwrap_or_default(), library));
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
