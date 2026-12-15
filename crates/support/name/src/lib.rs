mod config;
mod name;

use std::fmt::{self, Display};

use raddle_copy::Kind;
use raddle_option::TaskOption;
use raddle_toolchain::JavaTool;
use serde::Deserialize;
use strum::{Display, IntoStaticStr};

pub use name::{Configuration, Name, NameError, Noun, Project, Task, validate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr, Display)]
#[strum(serialize_all = "camelCase")]
pub enum TaskProperty {
    Command,
    Delete,
    From,
    Into,
    With,
    FilePermissions,
    DirPermissions,
    Archive,
    ArchiveBaseName,
    ArchiveClassifier,
    Source,
    Classpath,
    DestinationDirectory,
    Options,
    Title,
    MainClass,
    MainModule,
    JvmArgs,
    Args,
    ApplicationName,
    ExecutableDir,
    DefaultJvmOpts,
    OutputDirectory,
    JavaCompiler,
    JavadocTool,
    JavaLauncher,
    TestClassesDirs,
    Reports,
    Filter,
    TestFramework,
    IgnoreFailures,
    WebXml,
    Lib,
    LibDirName,
    AppDirectory,
    GenerateDeploymentDescriptor,
    DeploymentDescriptor,
    PluginClasspath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, IntoStaticStr)]
#[strum(prefix = "raddle.")]
pub enum TaskType {
    DefaultTask,
    Exec,
    Delete,
    Copy,
    Sync,
    Zip,
    Tar,
    Jar,
    War,
    Ear,
    JavaCompile,
    Javadoc,
    JavaExec,
    CreateStartScripts,
    Test,
    GeneratePluginDescriptors,
    PluginUnderTestMetadata,
    #[serde(skip)]
    GenerateMavenPom,
    #[serde(skip)]
    GenerateModuleMetadata,
    #[serde(skip)]
    PublishToMavenRepository,
    #[serde(skip)]
    PublishToMavenLocal,
    #[serde(skip)]
    GenerateIvyDescriptor,
    #[serde(skip)]
    PublishToIvyRepository,
    #[serde(skip)]
    Sign,
}

impl TaskType {
    #[must_use]
    pub fn type_name(self) -> (&'static str, &'static str) {
        let qualified: &'static str = self.into();
        (qualified.rsplit('.').next().unwrap_or(qualified), qualified)
    }

    const fn properties(self) -> &'static [&'static [TaskProperty]] {
        match self {
            Self::DefaultTask
            | Self::GenerateMavenPom
            | Self::GenerateModuleMetadata
            | Self::PublishToMavenRepository
            | Self::PublishToMavenLocal
            | Self::GenerateIvyDescriptor
            | Self::PublishToIvyRepository
            | Self::Sign => &[],
            Self::Exec => &[&[TaskProperty::Command]],
            Self::Delete => &[&[TaskProperty::Delete]],
            Self::Copy | Self::Sync => &[COPIED],
            Self::Zip | Self::Tar => &[COPIED, ARCHIVED],
            Self::Jar => &[COPIED, ARCHIVED, CLASSIFIED],
            Self::War => &[COPIED, ARCHIVED, CLASSIFIED, WEB],
            Self::Ear => &[COPIED, ARCHIVED, CLASSIFIED, ENTERPRISE],
            Self::JavaCompile => &[&[
                TaskProperty::Source,
                TaskProperty::Classpath,
                TaskProperty::DestinationDirectory,
                TaskProperty::Options,
                TaskProperty::JavaCompiler,
            ]],
            Self::Javadoc => &[&[
                TaskProperty::Source,
                TaskProperty::Classpath,
                TaskProperty::DestinationDirectory,
                TaskProperty::Title,
                TaskProperty::JavadocTool,
            ]],
            Self::JavaExec => &[&[
                TaskProperty::Classpath,
                TaskProperty::MainClass,
                TaskProperty::MainModule,
                TaskProperty::JvmArgs,
                TaskProperty::Args,
                TaskProperty::JavaLauncher,
            ]],
            Self::CreateStartScripts => &[&[
                TaskProperty::Classpath,
                TaskProperty::MainClass,
                TaskProperty::ApplicationName,
                TaskProperty::ExecutableDir,
                TaskProperty::DefaultJvmOpts,
                TaskProperty::OutputDirectory,
            ]],
            Self::Test => &[&[
                TaskProperty::TestClassesDirs,
                TaskProperty::Classpath,
                TaskProperty::JavaLauncher,
                TaskProperty::Reports,
                TaskProperty::Filter,
                TaskProperty::TestFramework,
                TaskProperty::IgnoreFailures,
            ]],
            Self::GeneratePluginDescriptors => &[&[TaskProperty::OutputDirectory]],
            Self::PluginUnderTestMetadata => &[&[TaskProperty::PluginClasspath, TaskProperty::OutputDirectory]],
        }
    }

    #[must_use]
    pub fn accepts(self, property: TaskProperty) -> bool {
        self.properties().iter().any(|group| group.contains(&property))
    }

    #[must_use]
    pub const fn options(self) -> &'static [TaskOption] {
        OPTIONS.split_at(if matches!(self, Self::Test) { 2 } else { 1 }).0
    }

    #[must_use]
    pub fn toolchain(self) -> Option<(JavaTool, TaskProperty)> {
        TOOLS.into_iter().find(|&(_, property)| self.accepts(property))
    }
}

const TOOLS: [(JavaTool, TaskProperty); 3] = [
    (JavaTool::Javac, TaskProperty::JavaCompiler),
    (JavaTool::Javadoc, TaskProperty::JavadocTool),
    (JavaTool::Java, TaskProperty::JavaLauncher),
];

const OPTIONS: &[TaskOption] = &[TaskOption::Rerun, TaskOption::Tests];

const COPIED: &[TaskProperty] = &[
    TaskProperty::From,
    TaskProperty::Into,
    TaskProperty::With,
    TaskProperty::FilePermissions,
    TaskProperty::DirPermissions,
];
const ARCHIVED: &[TaskProperty] = &[TaskProperty::Archive, TaskProperty::ArchiveBaseName];
const CLASSIFIED: &[TaskProperty] = &[TaskProperty::ArchiveClassifier];
const WEB: &[TaskProperty] = &[TaskProperty::Classpath, TaskProperty::WebXml];
const ENTERPRISE: &[TaskProperty] = &[
    TaskProperty::Lib,
    TaskProperty::LibDirName,
    TaskProperty::AppDirectory,
    TaskProperty::GenerateDeploymentDescriptor,
    TaskProperty::DeploymentDescriptor,
];

impl From<Kind> for TaskType {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Copy => Self::Copy,
            Kind::Sync => Self::Sync,
            Kind::Zip => Self::Zip,
            Kind::Tar => Self::Tar,
            Kind::Jar => Self::Jar,
            Kind::War => Self::War,
            Kind::Ear => Self::Ear,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingValue {
    task_type: TaskType,
    property: TaskProperty,
}

impl MissingValue {
    #[must_use]
    pub const fn new(task_type: TaskType, property: TaskProperty) -> Self {
        Self { task_type, property }
    }

    #[must_use]
    pub const fn task_type(self) -> TaskType {
        self.task_type
    }

    pub fn describe(self, task: impl Display) -> impl Display {
        let ((name, qualified), property) = (self.task_type.type_name(), self.property);
        fmt::from_fn(move |f| {
            write!(
                f,
                "A problem was found with the configuration of task '{task}' (type '{name}').\n  \
                 - Type '{qualified}' property '{property}' doesn't have a configured value.\n    \n    \
                 Reason: This property isn't marked as optional and no value has been configured.\n    \n    \
                 Possible solutions:\n      1. Assign a value to '{property}'.\n      \
                 2. Mark property '{property}' as optional."
            )
        })
    }
}
