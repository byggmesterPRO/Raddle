use std::{env, path::Path as FsPath};

use raddle_model::{Build, ProjectId, StartParameter};
use strum::EnumString;

use super::{
    config::PACKAGE_SEPARATOR,
    environment::{BuildEnvironment, build_environment},
    error::{ConnectionError, UnknownModelError},
    launcher::BuildLauncher,
    project::{GradleBuild, GradleProject},
};

#[derive(Debug, Clone, Copy)]
pub struct Connector<'a> {
    project_dir: &'a FsPath,
    user_home: Option<&'a FsPath>,
}

#[derive(Debug)]
pub struct Connection {
    build: Build,
    current: ProjectId,
}

#[derive(Debug, Clone)]
pub enum Model<'b> {
    GradleBuild(GradleBuild<'b>),
    GradleProject(GradleProject<'b>),
    BuildEnvironment(BuildEnvironment<'b>),
}

#[derive(Debug, Clone, Copy, EnumString)]
enum ModelType {
    #[strum(serialize = "GradleBuild", serialize = "org.gradle.tooling.model.gradle.GradleBuild")]
    GradleBuild,
    #[strum(serialize = "GradleProject", serialize = "org.gradle.tooling.model.GradleProject")]
    GradleProject,
    #[strum(
        serialize = "BuildEnvironment",
        serialize = "org.gradle.tooling.model.build.BuildEnvironment"
    )]
    BuildEnvironment,
}

impl<'a> Connector<'a> {
    #[must_use]
    pub const fn for_project_directory(project_dir: &'a FsPath) -> Self {
        Self {
            project_dir,
            user_home: None,
        }
    }

    #[must_use]
    pub const fn use_gradle_user_home_dir(mut self, user_home: &'a FsPath) -> Self {
        self.user_home = Some(user_home);
        self
    }

    pub fn connect(self) -> Result<Connection, ConnectionError> {
        let user_home = raddle_model::user_home(self.user_home, &[]);
        let parameter = StartParameter::new(user_home.as_deref(), env::vars_os(), Vec::new(), Vec::new());
        let (build, current) = raddle_model::load(self.project_dir, parameter)?;
        raddle_script::apply(&build)?;
        Ok(Connection { build, current })
    }
}

impl Connection {
    pub fn model<'n>(&self, name: &'n str) -> Result<Model<'_>, UnknownModelError<'n>> {
        let simple = name.rsplit(PACKAGE_SEPARATOR).next().unwrap_or(name);
        Ok(
            match name.parse::<ModelType>().map_err(|_| UnknownModelError(simple))? {
                ModelType::GradleBuild => Model::GradleBuild(GradleBuild::new(&self.build)),
                ModelType::GradleProject => Model::GradleProject(GradleBuild::new(&self.build).root_project()),
                ModelType::BuildEnvironment => Model::BuildEnvironment(build_environment(&self.build)),
            },
        )
    }

    #[must_use]
    pub const fn new_build<'w>(&self) -> BuildLauncher<'_, 'w> {
        BuildLauncher::new(&self.build, self.current)
    }
}
