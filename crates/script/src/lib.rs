use miette::Diagnostic;
use raddle_deps::ResolveError;
use raddle_model::{Build, Declared, PluginError, ProjectId};
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum ScriptError {
    #[error(transparent)]
    #[diagnostic(code(raddle::plugin))]
    Plugin(#[from] PluginError),
    #[error(transparent)]
    #[diagnostic(code(raddle::classpath))]
    Classpath(#[from] ResolveError),
}

pub fn apply(build: &Build) -> Result<(), ScriptError> {
    build.projects().ids().try_for_each(|project| classpath(build, project))
}

fn classpath(build: &Build, project: ProjectId) -> Result<(), ScriptError> {
    let configurations = build.configurations();
    let buildscript = configurations.buildscript(project);
    buildscript.resolve(|marker| raddle_deps::files(build, marker).is_ok())?;
    let classpath = buildscript.classpath();
    if configurations
        .dependencies(classpath)
        .any(|dependency| !matches!(dependency, Declared::Constraint { .. }))
    {
        raddle_deps::files(build, classpath)?;
    }
    Ok(buildscript.apply()?)
}
