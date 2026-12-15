use std::collections::BTreeMap;

use serde::Deserialize;

use super::{
    Action, FileNotation, FilePattern, FileSource, Implementation, Launch, LoadError, MainClass, MissingValue, Name,
    Provider, StartScripts, Task, TaskFile, TaskProperty, TaskType,
    config::{
        COMPILE_JAVA_TASK, EXECUTABLE_DIR, JAR_TASK, PROCESS_RESOURCES_TASK, RUN_TASK, RUNTIME_CLASSPATH,
        START_SCRIPTS_TASK,
    },
    distribute,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ApplicationFile {
    main_class: Option<Provider>,
    main_module: Option<String>,
    application_name: Option<String>,
    #[serde(default)]
    application_default_jvm_args: Vec<String>,
    executable_dir: Option<String>,
}

impl ApplicationFile {
    pub(crate) fn configure(
        self,
        tasks: &mut BTreeMap<Name<Task>, TaskFile>,
        project: &str,
    ) -> Result<Option<Provider>, LoadError> {
        let Self {
            main_class,
            main_module,
            application_name,
            application_default_jvm_args,
            executable_dir,
        } = self;
        let application_name = application_name.unwrap_or_else(|| project.to_owned());
        distribute(
            tasks,
            &application_name,
            Some(executable_dir.as_deref().unwrap_or(EXECUTABLE_DIR)),
        )?;
        if let Some(run) = tasks.get_mut(RUN_TASK) {
            let classpath = runtime_classpath(main_module.is_some());
            run.convene(
                Some(classpath),
                Launching {
                    main_class: Some(MainClass::Application),
                    main_module,
                    jvm_args: Some(Vec::from(application_default_jvm_args.as_slice())),
                    ..Launching::default()
                },
            );
        }
        if let Some(scripts) = tasks.get_mut(START_SCRIPTS_TASK) {
            scripts.convene(
                None,
                Launching {
                    main_class: Some(MainClass::Application),
                    application_name: Some(application_name),
                    executable_dir,
                    default_jvm_opts: Some(application_default_jvm_args),
                    ..Launching::default()
                },
            );
        }
        Ok(main_class)
    }
}

fn runtime_classpath(jars_only: bool) -> Vec<FileNotation<String>> {
    let tasks: &[&str] = if jars_only {
        &[JAR_TASK]
    } else {
        &[COMPILE_JAVA_TASK, PROCESS_RESOURCES_TASK]
    };
    tasks
        .iter()
        .copied()
        .map(FileNotation::outputs)
        .chain([FileNotation::configuration(RUNTIME_CLASSPATH)])
        .collect()
}

impl TaskFile {
    pub(super) const fn launching(&mut self) -> Launching {
        Launching {
            main_class: self.main_class.take(),
            main_module: self.main_module.take(),
            jvm_args: self.jvm_args.take(),
            args: self.args.take(),
            application_name: self.application_name.take(),
            executable_dir: self.executable_dir.take(),
            default_jvm_opts: self.default_jvm_opts.take(),
            output_directory: self.output_directory.take(),
        }
    }

    fn convene(&mut self, classpath: Option<Vec<FileNotation<String>>>, conventions: Launching) {
        let Launching {
            main_class,
            main_module,
            jvm_args,
            args,
            application_name,
            executable_dir,
            default_jvm_opts,
            output_directory,
        } = conventions;
        self.classpath = self.classpath.take().or(classpath);
        self.main_class = self.main_class.take().or(main_class);
        self.main_module = self.main_module.take().or(main_module);
        self.jvm_args = self.jvm_args.take().or(jvm_args);
        self.args = self.args.take().or(args);
        self.application_name = self.application_name.take().or(application_name);
        self.executable_dir = self.executable_dir.take().or(executable_dir);
        self.default_jvm_opts = self.default_jvm_opts.take().or(default_jvm_opts);
        self.output_directory = self.output_directory.take().or(output_directory);
    }
}

#[derive(Default)]
pub struct Launching {
    pub main_class: Option<MainClass>,
    pub main_module: Option<String>,
    pub jvm_args: Option<Vec<String>>,
    pub args: Option<Vec<String>>,
    pub application_name: Option<String>,
    pub executable_dir: Option<String>,
    pub default_jvm_opts: Option<Vec<String>>,
    pub output_directory: Option<String>,
}

impl Launching {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::MainClass, self.main_class.is_some()),
            (TaskProperty::MainModule, self.main_module.is_some()),
            (TaskProperty::JvmArgs, self.jvm_args.is_some()),
            (TaskProperty::Args, self.args.is_some()),
            (TaskProperty::ApplicationName, self.application_name.is_some()),
            (TaskProperty::ExecutableDir, self.executable_dir.is_some()),
            (TaskProperty::DefaultJvmOpts, self.default_jvm_opts.is_some()),
            (TaskProperty::OutputDirectory, self.output_directory.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    pub fn java_exec(self, classpath: Vec<FileSource>, infer_module_path: bool) -> Implementation {
        let Self {
            main_class,
            main_module,
            jvm_args,
            args,
            ..
        } = self;
        let launch = Launch {
            classpath,
            main_class: main_class.unwrap_or_default(),
            main_module: main_module.filter(|_| infer_module_path),
            jvm_args: jvm_args.unwrap_or_default(),
        };
        Implementation::Action(Action::JavaExec(launch, args.unwrap_or_default()))
    }

    pub fn start_scripts(self, classpath: Vec<FileSource>) -> Implementation {
        let Self {
            main_class,
            application_name,
            executable_dir,
            default_jvm_opts,
            output_directory,
            ..
        } = self;
        let missing = |property| Implementation::Invalid(MissingValue::new(TaskType::CreateStartScripts, property));
        match (application_name, output_directory) {
            (None, _) => missing(TaskProperty::ApplicationName),
            (_, None) => missing(TaskProperty::OutputDirectory),
            (Some(application_name), Some(output)) => {
                Implementation::Action(Action::CreateStartScripts(StartScripts {
                    launch: Launch {
                        classpath,
                        main_class: main_class.unwrap_or_default(),
                        main_module: None,
                        jvm_args: default_jvm_opts.unwrap_or_default(),
                    },
                    application_name,
                    executable_dir: executable_dir.unwrap_or_else(|| EXECUTABLE_DIR.to_owned()),
                    output: FilePattern::path(output),
                }))
            }
        }
    }
}
