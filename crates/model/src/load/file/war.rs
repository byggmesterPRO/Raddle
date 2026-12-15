use std::iter;

use super::{
    FileNotation, TaskFile, TaskType,
    config::{COMPILE_JAVA_TASK, PROCESS_RESOURCES_TASK, PROVIDED_RUNTIME, RUNTIME_CLASSPATH, WEB_APP_DIRECTORY},
};

impl TaskFile {
    pub(crate) fn war_conventions(&mut self) {
        if self.task_type != Some(TaskType::War) {
            return;
        }
        let web_app = iter::once(FileNotation::Pattern(WEB_APP_DIRECTORY.to_owned()));
        self.from = Some(web_app.chain(self.from.take().into_iter().flatten()).collect());
        self.classpath.get_or_insert_with(|| {
            vec![
                FileNotation::outputs(COMPILE_JAVA_TASK),
                FileNotation::outputs(PROCESS_RESOURCES_TASK),
                FileNotation::excluding(RUNTIME_CLASSPATH, PROVIDED_RUNTIME),
            ]
        });
    }
}
