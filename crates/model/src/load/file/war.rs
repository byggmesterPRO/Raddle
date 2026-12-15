use std::{collections::BTreeMap, iter};

use super::{
    FileNotation, Name, Task, TaskFile, TaskType,
    config::{COMPILE_JAVA_TASK, PROCESS_RESOURCES_TASK, PROVIDED_RUNTIME, RUNTIME_CLASSPATH, WEB_APP_DIRECTORY},
};

pub fn war_conventions(tasks: &mut BTreeMap<Name<Task>, TaskFile>) {
    tasks
        .values_mut()
        .filter(|task| task.task_type == Some(TaskType::War))
        .for_each(|task| {
            let web_app = iter::once(FileNotation::Pattern(WEB_APP_DIRECTORY.to_owned()));
            task.from = Some(web_app.chain(task.from.take().into_iter().flatten()).collect());
            task.classpath.get_or_insert_with(|| {
                vec![
                    FileNotation::outputs(COMPILE_JAVA_TASK),
                    FileNotation::outputs(PROCESS_RESOURCES_TASK),
                    FileNotation::excluding(RUNTIME_CLASSPATH, PROVIDED_RUNTIME),
                ]
            });
        });
}
