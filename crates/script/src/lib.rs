use miette::Diagnostic;
use raddle_deps::ResolveError;
use raddle_model::{Build, PluginError};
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
    let configurations = build.configurations();
    build.projects().ids().try_for_each(|project| {
        configurations.buildscript(
            project,
            (
                |marker| raddle_deps::files(build, marker).is_ok(),
                |classpath| {
                    raddle_deps::files(build, classpath)
                        .map(drop)
                        .map_err(ScriptError::from)
                },
            ),
        )
    })
}
