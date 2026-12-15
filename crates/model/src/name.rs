use std::{borrow::Borrow, marker::PhantomData};

use enum_map::Enum;
use itertools::Itertools;
use serde::Deserialize;
use strum::{Display, EnumCount, IntoStaticStr};
use thiserror::Error;

use super::{
    JavaTool, Path, TaskOption,
    config::{FORBIDDEN, FORBIDDEN_AT_EDGE},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum, EnumCount)]
pub enum Role {
    Destroyer,
    Producer,
}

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

pub trait Noun {
    const DESCRIPTION: &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Task {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Project {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Configuration {}

impl Noun for Task {
    const DESCRIPTION: &'static str = "task name";
}

impl Noun for Project {
    const DESCRIPTION: &'static str = "project name";
}

impl Noun for Configuration {
    const DESCRIPTION: &'static str = "configuration name";
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String", bound = "N: Noun")]
pub struct Name<N> {
    text: String,
    noun: PhantomData<N>,
}

impl<N: Noun> Name<N> {
    pub fn into_string(self) -> String {
        self.text
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl<N> Borrow<str> for Name<N> {
    fn borrow(&self) -> &str {
        &self.text
    }
}

impl<N: Noun> TryFrom<String> for Name<N> {
    type Error = NameError;

    fn try_from(text: String) -> Result<Self, NameError> {
        validate(&text, N::DESCRIPTION).map(|()| Self {
            text,
            noun: PhantomData,
        })
    }
}

#[derive(Debug, Error)]
pub enum NameError {
    #[error("The {0} must not be empty.")]
    Empty(&'static str),
    #[error(
        "The {description} '{name}' must not contain any of the following characters: [{}].",
        FORBIDDEN.iter().format(", ")
    )]
    Forbidden { description: &'static str, name: String },
    #[error("The {description} '{name}' must not start or end with a '{FORBIDDEN_AT_EDGE}'.")]
    Edge { description: &'static str, name: String },
    #[error("Included build '{0}' does not exist.")]
    MissingBuild(String),
    #[error("Included build '{0}' is not a directory.")]
    BuildNotDirectory(String),
    #[error("Included build {0} has build name 'buildSrc' which cannot be used as it is a reserved name.")]
    ReservedBuild(String),
    #[error("Included build {dir} has build path {path} which is the same as included build {existing}")]
    SamePath { dir: String, path: Path, existing: String },
    #[error("Included build in {dir} has name '{name}' which is the same as a project of the main build.")]
    ProjectName { dir: String, name: String },
}

pub fn validate(name: &str, description: &'static str) -> Result<(), NameError> {
    let owned = || name.to_owned();
    if name.is_empty() {
        Err(NameError::Empty(description))
    } else if name.contains(FORBIDDEN) {
        Err(NameError::Forbidden {
            description,
            name: owned(),
        })
    } else if name.starts_with(FORBIDDEN_AT_EDGE) || name.ends_with(FORBIDDEN_AT_EDGE) {
        Err(NameError::Edge {
            description,
            name: owned(),
        })
    } else {
        Ok(())
    }
}
