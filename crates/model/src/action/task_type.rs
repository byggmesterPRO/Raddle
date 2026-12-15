use raddle_copy::Kind;
use serde::Deserialize;
use strum::{Display, IntoStaticStr};

use super::{Action, Development, JavaTool, PublishingAction, TaskOption};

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
    PluginClasspath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, IntoStaticStr, Display)]
pub enum TaskType {
    DefaultTask,
    Exec,
    Delete,
    Copy,
    Sync,
    Zip,
    Tar,
    Jar,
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
    pub(crate) const fn qualified(self) -> &'static str {
        match self {
            Self::DefaultTask => "raddle.DefaultTask",
            Self::Exec => "raddle.Exec",
            Self::Delete => "raddle.Delete",
            Self::Copy => "raddle.Copy",
            Self::Sync => "raddle.Sync",
            Self::Zip => "raddle.Zip",
            Self::Tar => "raddle.Tar",
            Self::Jar => "raddle.Jar",
            Self::JavaCompile => "raddle.JavaCompile",
            Self::Javadoc => "raddle.Javadoc",
            Self::JavaExec => "raddle.JavaExec",
            Self::CreateStartScripts => "raddle.CreateStartScripts",
            Self::Test => "raddle.Test",
            Self::GeneratePluginDescriptors => "raddle.GeneratePluginDescriptors",
            Self::PluginUnderTestMetadata => "raddle.PluginUnderTestMetadata",
            Self::GenerateMavenPom => "raddle.GenerateMavenPom",
            Self::GenerateModuleMetadata => "raddle.GenerateModuleMetadata",
            Self::PublishToMavenRepository => "raddle.PublishToMavenRepository",
            Self::PublishToMavenLocal => "raddle.PublishToMavenLocal",
            Self::GenerateIvyDescriptor => "raddle.GenerateIvyDescriptor",
            Self::PublishToIvyRepository => "raddle.PublishToIvyRepository",
            Self::Sign => "raddle.Sign",
        }
    }

    pub(crate) const fn properties(self) -> &'static [TaskProperty] {
        match self {
            Self::DefaultTask
            | Self::GenerateMavenPom
            | Self::GenerateModuleMetadata
            | Self::PublishToMavenRepository
            | Self::PublishToMavenLocal
            | Self::GenerateIvyDescriptor
            | Self::PublishToIvyRepository
            | Self::Sign => &[],
            Self::Exec => &[TaskProperty::Command],
            Self::Delete => &[TaskProperty::Delete],
            Self::Copy | Self::Sync => COPIED.split_at(COPIED.len() - 3).0,
            Self::Zip | Self::Tar => COPIED.split_at(COPIED.len() - 1).0,
            Self::Jar => COPIED,
            Self::JavaCompile => &[
                TaskProperty::Source,
                TaskProperty::Classpath,
                TaskProperty::DestinationDirectory,
                TaskProperty::Options,
                TaskProperty::JavaCompiler,
            ],
            Self::Javadoc => &[
                TaskProperty::Source,
                TaskProperty::Classpath,
                TaskProperty::DestinationDirectory,
                TaskProperty::Title,
                TaskProperty::JavadocTool,
            ],
            Self::JavaExec => &[
                TaskProperty::Classpath,
                TaskProperty::MainClass,
                TaskProperty::MainModule,
                TaskProperty::JvmArgs,
                TaskProperty::Args,
                TaskProperty::JavaLauncher,
            ],
            Self::CreateStartScripts => &[
                TaskProperty::Classpath,
                TaskProperty::MainClass,
                TaskProperty::ApplicationName,
                TaskProperty::ExecutableDir,
                TaskProperty::DefaultJvmOpts,
                TaskProperty::OutputDirectory,
            ],
            Self::Test => &[
                TaskProperty::TestClassesDirs,
                TaskProperty::Classpath,
                TaskProperty::JavaLauncher,
                TaskProperty::Reports,
                TaskProperty::Filter,
                TaskProperty::TestFramework,
                TaskProperty::IgnoreFailures,
            ],
            Self::GeneratePluginDescriptors => &[TaskProperty::OutputDirectory],
            Self::PluginUnderTestMetadata => &[TaskProperty::PluginClasspath, TaskProperty::OutputDirectory],
        }
    }

    pub(crate) const fn options(self) -> &'static [TaskOption] {
        OPTIONS.split_at(if matches!(self, Self::Test) { 2 } else { 1 }).0
    }

    pub(crate) fn toolchain(self) -> Option<(JavaTool, TaskProperty)> {
        TOOLS
            .into_iter()
            .find(|(_, property)| self.properties().contains(property))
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
    TaskProperty::Archive,
    TaskProperty::ArchiveBaseName,
    TaskProperty::ArchiveClassifier,
];

impl From<&Action> for TaskType {
    fn from(action: &Action) -> Self {
        match action {
            Action::Exec(_) => Self::Exec,
            Action::Clean(_) | Action::Delete(_) => Self::Delete,
            Action::Copy(copied) => copied.kind.into(),
            Action::JavaCompile(_) => Self::JavaCompile,
            Action::Javadoc(_) => Self::Javadoc,
            Action::JavaExec(..) => Self::JavaExec,
            Action::CreateStartScripts(_) => Self::CreateStartScripts,
            Action::Test(_) => Self::Test,
            Action::Publishing(action) => action.into(),
            Action::PluginDevelopment(development) => development.into(),
        }
    }
}

impl From<Kind> for TaskType {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Copy => Self::Copy,
            Kind::Sync => Self::Sync,
            Kind::Zip => Self::Zip,
            Kind::Tar => Self::Tar,
            Kind::Jar => Self::Jar,
        }
    }
}

impl From<&PublishingAction> for TaskType {
    fn from(action: &PublishingAction) -> Self {
        match action {
            PublishingAction::GenerateMavenPom(..) => Self::GenerateMavenPom,
            PublishingAction::GenerateIvyDescriptor(..) => Self::GenerateIvyDescriptor,
            PublishingAction::GenerateModuleMetadata(..) => Self::GenerateModuleMetadata,
            PublishingAction::PublishToMavenLocal(_) => Self::PublishToMavenLocal,
            PublishingAction::PublishToMavenRepository(..) => Self::PublishToMavenRepository,
            PublishingAction::PublishToIvyRepository(..) => Self::PublishToIvyRepository,
            PublishingAction::Sign(_) => Self::Sign,
        }
    }
}

impl From<&Development> for TaskType {
    fn from(development: &Development) -> Self {
        match development {
            Development::Descriptors(..) => Self::GeneratePluginDescriptors,
            Development::Metadata(..) => Self::PluginUnderTestMetadata,
        }
    }
}
