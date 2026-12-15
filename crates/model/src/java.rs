use std::{fmt, path::Path as FsPath};

use raddle_testing_jvm::Framework;
use raddle_toolchain::{Environment, Registry, Spec, Unavailable, major_version};
pub use raddle_toolchain::{JavaTool, Toolchain};
use serde::{
    Deserialize, Deserializer,
    de::{self, Visitor},
};
use thiserror::Error;
use typed_index_collections::TiVec;

use super::{
    FilePattern, FileSource, MainClass, Path, ProjectId, Properties, Scope,
    config::{HIGHEST_JAVA_VERSION, LEGACY_JAVA_VERSION, RELEASE_FLAG},
    name::TaskProperty,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JavaVersion(u8);

impl JavaVersion {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        major_version(text).map(Self::of)
    }

    fn of(major: u32) -> Self {
        Self(u8::try_from(major.min(HIGHEST_JAVA_VERSION)).unwrap_or(u8::MAX))
    }

    #[must_use]
    pub fn major(self) -> u32 {
        u32::from(self.0)
    }
}

impl fmt::Display for JavaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let legacy = if self.major() <= LEGACY_JAVA_VERSION { "1." } else { "" };
        write!(f, "{legacy}{}", self.0)
    }
}

struct VersionVisitor;

impl Visitor<'_> for VersionVisitor {
    type Value = JavaVersion;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a java version")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<JavaVersion, E> {
        JavaVersion::parse(text)
            .ok_or_else(|| E::custom(format_args!("Could not determine Java version from '{text}'.")))
    }

    fn visit_i64<E: de::Error>(self, number: i64) -> Result<JavaVersion, E> {
        u32::try_from(number)
            .ok()
            .filter(|&major| major > 0)
            .map(JavaVersion::of)
            .ok_or_else(|| E::custom(format_args!("Could not determine Java version from '{number}'.")))
    }
}

impl<'de> Deserialize<'de> for JavaVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(VersionVisitor)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Compatibility {
    pub source: Option<JavaVersion>,
    pub target: Option<JavaVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compile {
    pub source: Vec<FileSource>,
    pub(crate) inputs: (Vec<FileSource>, usize),
    pub destination: FilePattern,
    pub headers: Option<String>,
    pub generated: Option<String>,
    pub arguments: Vec<String>,
    pub module_version: Option<String>,
    pub infer_module_path: bool,
    pub(crate) release: Option<u8>,
    pub(crate) compatibility: Compatibility,
}

impl Compile {
    #[must_use]
    pub fn paths(&self) -> (&[FileSource], &[FileSource]) {
        self.inputs.0.split_at(self.inputs.1)
    }

    #[must_use]
    pub fn language(&self, toolchain: &Toolchain) -> Option<Language> {
        let source = self
            .compatibility
            .source
            .or_else(|| toolchain.major().map(JavaVersion::of))?;
        let target = self.compatibility.target.unwrap_or(source);
        let flagged = self.arguments.iter().position(|argument| argument == RELEASE_FLAG);
        Some(match (self.release, flagged) {
            (Some(release), _) => Language::Release(release),
            (None, Some(flag)) => Language::Flagged {
                release: self.arguments.get(flag + 1).and_then(|release| release.parse().ok()),
                source,
                target,
            },
            (None, None) => Language::Compatibility { source, target },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Release(u8),
    Flagged {
        release: Option<u32>,
        source: JavaVersion,
        target: JavaVersion,
    },
    Compatibility {
        source: JavaVersion,
        target: JavaVersion,
    },
}

impl Language {
    #[must_use]
    pub const fn source(self) -> Option<JavaVersion> {
        match self {
            Self::Release(_) => None,
            Self::Flagged { source, .. } | Self::Compatibility { source, .. } => Some(source),
        }
    }

    pub(crate) fn target_jvm(self) -> u32 {
        match self {
            Self::Release(release) => u32::from(release),
            Self::Flagged { release, target, .. } => release.unwrap_or_else(|| target.major()),
            Self::Compatibility { target, .. } => target.major(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Javadoc {
    pub source: Vec<FileSource>,
    pub classpath: Vec<FileSource>,
    pub destination: FilePattern,
    pub title: String,
    pub infer_module_path: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub classpath: Vec<FileSource>,
    pub main_class: MainClass,
    pub main_module: Option<String>,
    pub jvm_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartScripts {
    pub launch: Launch,
    pub application_name: String,
    pub executable_dir: String,
    pub output: FilePattern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    pub(crate) classes: Vec<FileSource>,
    pub(crate) classpath: Vec<FileSource>,
    pub(crate) reports: [FilePattern; 2],
    pub(crate) selection: (Framework, Vec<String>, [usize; 3]),
    pub(crate) ignore_failures: bool,
}

impl Test {
    #[must_use]
    pub fn classes(&self) -> &[FileSource] {
        &self.classes
    }

    #[must_use]
    pub fn classpath(&self) -> &[FileSource] {
        &self.classpath
    }

    #[must_use]
    pub const fn reports(&self) -> &[FilePattern; 2] {
        &self.reports
    }

    #[must_use]
    pub fn filter(&self) -> (&[String], &[String]) {
        let (_, patterns, [excludes, tags, _]) = &self.selection;
        (&patterns[..*excludes], &patterns[*excludes..*tags])
    }

    #[must_use]
    pub fn framework(&self) -> (Framework, &[String], &[String]) {
        let (framework, patterns, [_, tags, excluded]) = &self.selection;
        (*framework, &patterns[*tags..*excluded], &patterns[*excluded..])
    }

    #[must_use]
    pub const fn ignores_failures(&self) -> bool {
        self.ignore_failures
    }
}

#[derive(Debug)]
pub(crate) struct Toolchains {
    registry: Registry,
    specs: TiVec<ProjectId, Spec>,
}

impl Toolchains {
    pub(crate) fn resolve<'a>(
        specs: TiVec<ProjectId, Spec>,
        requests: impl Iterator<Item = (ProjectId, Option<&'a Spec>)>,
        properties: &Properties,
    ) -> Self {
        let requested = requests.map(|(project, spec)| spec.unwrap_or(&specs[project]));
        Self {
            registry: Registry::discover(&Host(properties), requested),
            specs,
        }
    }

    pub(crate) fn find(
        &self,
        (project, task): (ProjectId, &Path),
        request: Option<(JavaTool, TaskProperty, Option<&Spec>)>,
    ) -> Result<&Toolchain, Calculation> {
        let (tool, property, spec) = request.unwrap_or((JavaTool::Java, TaskProperty::JavaLauncher, None));
        self.registry
            .find(spec.unwrap_or(&self.specs[project]), tool)
            .map_err(|source| Calculation {
                task: task.to_owned(),
                property,
                source,
            })
    }
}

#[derive(Debug, Error)]
#[error("Failed to calculate the value of task '{task}' property '{property}'.")]
pub struct Calculation {
    task: Path,
    property: TaskProperty,
    #[source]
    source: Unavailable,
}

impl Calculation {
    #[must_use]
    pub const fn task(&self) -> &Path {
        &self.task
    }

    #[must_use]
    pub fn property(&self) -> &'static str {
        self.property.into()
    }
}

struct Host<'a>(&'a Properties);

impl Environment for Host<'_> {
    fn property(&self, name: &str) -> Option<&str> {
        self.0.get(Scope::Build, name)
    }

    fn gradle_user_home(&self) -> Option<&FsPath> {
        self.0.gradle_user_home()
    }
}

#[cfg(test)]
mod tests {
    use super::JavaVersion;

    #[test]
    fn java_versions_parse_like_gradle() {
        let parsed = "1.8 8 11 1.8.0_202 21.0.2 17. 40 1.0 08 x  1..8 .5"
            .split(' ')
            .map(|text| JavaVersion::parse(text).map_or_else(String::new, |version| version.to_string()))
            .collect::<Vec<_>>();
        assert_eq!(parsed.join(","), "1.8,1.8,11,1.8,21,17,32,,,,,,");
    }
}
