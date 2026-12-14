use std::{io, path::PathBuf};

use miette::Diagnostic;
use raddle_plan::PlanError;
use thiserror::Error;

#[derive(Debug, Error, Diagnostic)]
pub enum CacheError {
    #[error("could not access the configuration cache at {}", .path.display())]
    #[diagnostic(code(raddle::configuration_cache))]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not read or write the configuration cache entry")]
    #[diagnostic(code(raddle::configuration_cache))]
    Encode(#[from] postcard::Error),
    #[error("could not write the configuration cache summary")]
    #[diagnostic(code(raddle::configuration_cache))]
    Console(#[source] io::Error),
    #[error(transparent)]
    #[diagnostic(transparent)]
    Plan(#[from] PlanError),
}
