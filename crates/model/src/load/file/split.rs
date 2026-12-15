use std::borrow::Cow;

use derive_more::From;
use enum_map::EnumMap;

use super::{
    Action, Command, FilePattern, Implementation, JavaTool, Javadoc, Launching, MissingValue, Notations, OptionsFile,
    Patterns, Reference, Relation, Relations, Resolve, Spec, TaskFile, TaskProperty, TaskSpec, TaskType, Testing,
    Unresolved, config::JAVADOC_DIRECTORY, copy::Copying, files, patterns,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownProperty {
    pub property: TaskProperty,
    pub task_type: TaskType,
}

#[derive(Debug, From)]
pub enum Invalid {
    Property(UnknownProperty),
    Reference(Unresolved),
}

struct Tools {
    compiler: Option<Spec>,
    javadoc: Option<Spec>,
    launcher: Option<Spec>,
}

impl TaskFile {
    const fn tools(&mut self) -> Tools {
        Tools {
            compiler: self.java_compiler.take(),
            javadoc: self.javadoc_tool.take(),
            launcher: self.java_launcher.take(),
        }
    }
}

impl Tools {
    fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::JavaCompiler, self.compiler.is_some()),
            (TaskProperty::JavadocTool, self.javadoc.is_some()),
            (TaskProperty::JavaLauncher, self.launcher.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    fn into_spec(self, tool: JavaTool) -> Option<Spec> {
        match tool {
            JavaTool::Javac => self.compiler,
            JavaTool::Javadoc => self.javadoc,
            JavaTool::Java => self.launcher,
        }
    }
}

struct TypedProperties {
    command: Option<Command>,
    delete: Option<Vec<String>>,
    copying: Copying,
    source: Patterns,
    classpath: Notations,
    destination_directory: Option<String>,
    options: Option<OptionsFile>,
    title: Option<String>,
    launching: Launching,
    testing: Testing,
    tools: Tools,
}

impl TypedProperties {
    fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::Command, self.command.is_some()),
            (TaskProperty::Delete, self.delete.is_some()),
        ]
        .into_iter()
        .chain(self.copying.given().map(|property| (property, true)))
        .chain([
            (TaskProperty::Source, self.source.is_some()),
            (TaskProperty::Classpath, self.classpath.is_some()),
            (TaskProperty::DestinationDirectory, self.destination_directory.is_some()),
            (TaskProperty::Options, self.options.is_some()),
            (TaskProperty::Title, self.title.is_some()),
        ])
        .filter_map(|(property, given)| given.then_some(property))
        .chain(self.launching.given())
        .chain(self.testing.given())
        .chain(self.tools.given())
    }

    fn into_implementation(
        self,
        task_type: Option<TaskType>,
        resolver: &impl Resolve,
    ) -> Result<(Option<Implementation>, Option<Spec>), Invalid> {
        let task_type = task_type.unwrap_or_else(|| {
            if self.command.is_some() {
                TaskType::Exec
            } else {
                TaskType::DefaultTask
            }
        });
        if let Some(property) = self.given().find(|property| !task_type.accepts(*property)) {
            return Err(UnknownProperty { property, task_type }.into());
        }
        let Self {
            command,
            delete,
            copying,
            source,
            classpath,
            destination_directory,
            options,
            title,
            launching,
            testing,
            tools,
        } = self;
        let toolchain = task_type.toolchain().and_then(|(tool, _)| tools.into_spec(tool));
        let missing = |property| Implementation::Invalid(MissingValue::new(task_type, property));
        let action = |action| Implementation::Action(action);
        let implementation = match task_type {
            TaskType::DefaultTask
            | TaskType::GenerateMavenPom
            | TaskType::GenerateModuleMetadata
            | TaskType::PublishToMavenRepository
            | TaskType::PublishToMavenLocal
            | TaskType::GenerateIvyDescriptor
            | TaskType::PublishToIvyRepository
            | TaskType::Sign => None,
            TaskType::Exec => Some(command.map_or_else(
                || missing(TaskProperty::Command),
                |command| action(Action::Exec(command)),
            )),
            TaskType::Delete => Some(action(Action::Delete(
                delete.into_iter().flatten().map(FilePattern::path).collect(),
            ))),
            TaskType::Copy
            | TaskType::Sync
            | TaskType::Zip
            | TaskType::Tar
            | TaskType::Jar
            | TaskType::War
            | TaskType::Ear => copying.implementation(task_type, classpath, resolver)?,
            TaskType::JavaCompile => Some(match (classpath, destination_directory) {
                (None, _) => missing(TaskProperty::Classpath),
                (_, None) => missing(TaskProperty::DestinationDirectory),
                (classpath, Some(destination)) => action(Action::JavaCompile(
                    options
                        .unwrap_or_default()
                        .compile((source, classpath, destination), resolver)?,
                )),
            }),
            TaskType::Javadoc => Some(action(Action::Javadoc(Javadoc {
                source: patterns(source, resolver)?,
                classpath: files(classpath, resolver)?,
                destination: FilePattern::path(destination_directory.unwrap_or_else(|| JAVADOC_DIRECTORY.to_owned())),
                title: title.unwrap_or_else(|| resolver.api_title()),
                infer_module_path: resolver.infers_module_path(),
            }))),
            TaskType::JavaExec => Some(launching.java_exec(files(classpath, resolver)?, resolver.infers_module_path())),
            TaskType::CreateStartScripts => Some(launching.start_scripts(files(classpath, resolver)?)),
            TaskType::Test => Some(testing.test(files(classpath, resolver)?, resolver)?),
        };
        Ok((implementation, toolchain))
    }
}

pub fn split(mut task: TaskFile, resolver: &impl Resolve) -> Result<(TaskSpec, Relations), Invalid> {
    let (launching, testing, tools) = (task.launching(), task.testing(), task.tools());
    let copying = task.copying();
    let TaskFile {
        description,
        group,
        task_type,
        command,
        delete,
        source,
        classpath,
        destination_directory,
        options,
        title,
        inputs,
        sources,
        outputs,
        destroys,
        enabled,
        only_if,
        cacheable,
        timeout,
        depends_on,
        must_run_after,
        should_run_after,
        finalized_by,
        ..
    } = task;
    let typed = TypedProperties {
        command,
        delete,
        copying,
        source,
        classpath,
        destination_directory,
        options,
        title,
        launching,
        testing,
        tools,
    };
    let (implementation, toolchain) = typed.into_implementation(task_type, resolver)?;
    let spec = TaskSpec {
        description: description.map(Cow::Owned),
        group: group.map(Cow::Owned),
        implementation,
        inputs: patterns(Some(inputs), resolver)?,
        sources: patterns(Some(sources), resolver)?,
        outputs,
        destroys,
        enabled: enabled.unwrap_or(true),
        only_if,
        cacheable,
        timeout,
        toolchain,
    };
    let references: EnumMap<Relation, Vec<Reference>> =
        EnumMap::from_array([depends_on, must_run_after, should_run_after, finalized_by]);
    let relations = EnumMap::try_from_fn(|relation| {
        references[relation]
            .iter()
            .map(|reference| resolver.task(reference))
            .collect()
    })?;
    Ok((spec, relations))
}
