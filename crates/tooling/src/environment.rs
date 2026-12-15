use std::{path::Path as FsPath, str::SplitWhitespace};

use raddle_model::{Build, Projects, Scope};

use super::{
    config::{JAVA_HOME_PROPERTY, JVM_ARGUMENTS_PROPERTY, VERSION},
    project::BuildIdentifier,
};

#[derive(Debug, Clone)]
pub struct BuildEnvironment<'b> {
    pub build_identifier: BuildIdentifier<'b>,
    pub gradle: GradleEnvironment<'b>,
    pub java: JavaEnvironment<'b>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradleEnvironment<'b> {
    pub gradle_user_home: Option<&'b FsPath>,
    pub gradle_version: &'static str,
}

#[derive(Debug, Clone)]
pub struct JavaEnvironment<'b> {
    pub java_home: Option<&'b FsPath>,
    pub jvm_arguments: SplitWhitespace<'b>,
}

pub(crate) fn build_environment(build: &Build) -> BuildEnvironment<'_> {
    let properties = build.properties();
    BuildEnvironment {
        build_identifier: BuildIdentifier {
            root_dir: build.projects().dir(Projects::ROOT),
        },
        gradle: GradleEnvironment {
            gradle_user_home: properties.gradle_user_home(),
            gradle_version: VERSION,
        },
        java: JavaEnvironment {
            java_home: properties.get(Scope::Build, JAVA_HOME_PROPERTY).map(FsPath::new),
            jvm_arguments: properties
                .get(Scope::Build, JVM_ARGUMENTS_PROPERTY)
                .unwrap_or_default()
                .split_whitespace(),
        },
    }
}
