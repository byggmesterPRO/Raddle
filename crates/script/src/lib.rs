use miette::Diagnostic;
use raddle_deps::ResolveError;
use raddle_model::{Build, PluginError, ProjectId};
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
    configurations
        .plugins(project)
        .try_for_each(|(request, marker)| match raddle_deps::files(build, marker) {
            Ok(_) => Ok(()),
            Err(_) => Err(configurations.unresolved(request)),
        })?;
    let classpath = configurations.script(project);
    if configurations.dependencies(classpath).next().is_some() {
        raddle_deps::files(build, classpath)?;
    }
    Ok(configurations
        .plugins(project)
        .try_for_each(|(request, _)| request.applying())?)
}
