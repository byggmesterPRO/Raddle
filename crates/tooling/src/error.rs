use miette::Diagnostic;
use raddle_exec::{BuildFailure, HistoryError};
use raddle_model::LoadError;
use raddle_plan::PlanError;
use raddle_script::ScriptError;
use thiserror::Error;

use super::config::VERSION;

#[derive(Debug, Error, Diagnostic)]
pub enum ConnectionError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Load(#[from] LoadError),
    #[error(transparent)]
    #[diagnostic(transparent)]
    Script(#[from] ScriptError),
}

#[derive(Debug, Error)]
#[error("No model of type '{0}' is available in this build.")]
pub struct UnknownModelError<'n>(pub(crate) &'n str);

#[derive(Debug, Error)]
pub enum BuildError<'b> {
    #[error("Could not execute build using Raddle {VERSION}.")]
    Plan(#[from] PlanError),
    #[error("Could not execute build using Raddle {VERSION}.")]
    History(#[from] HistoryError),
    #[error("Could not execute build using Raddle {VERSION}.")]
    Failed {
        failures: Vec<BuildFailure<'b>>,
        #[source]
        cause: BuildFailures,
    },
}

#[derive(Debug, Error)]
#[error("Build completed with {0} failures.")]
pub struct BuildFailures(pub(crate) usize);
