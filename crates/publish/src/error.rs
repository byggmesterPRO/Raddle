use std::{fmt, io, path::PathBuf};

use raddle_model::IDENTIFIER_PATTERN;
use thiserror::Error;

use super::config::{
    ARTIFACT_ID, ARTIFACT_NAME_FIELD, ARTIFACT_TYPE_FIELD, CLASSIFIER_FIELD, EXTENSION_FIELD, GROUP_ID,
    MODULE_NAME_FIELD, ORGANISATION_FIELD, REVISION_FIELD, VERSION_FIELD,
};

#[derive(Debug, Error)]
pub enum PublishError {
    #[error(transparent)]
    Generate(#[from] Failure),
    #[error("Cannot perform signing task '{0}' because it has no configured signatory")]
    Signatory(String),
    #[error("{0}")]
    Key(String),
    #[error("Failed to publish publication '{publication}' to repository '{repository}'")]
    Publish {
        publication: String,
        repository: String,
        #[source]
        cause: Failure,
    },
}

#[derive(Debug, Error)]
pub enum Failure {
    #[error("Could not write file '{}'.", .path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not read file '{}'.", .path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "Publishing is not able to resolve a dependency on a project with multiple publications that have different coordinates.\nFound the following publications in {project}:{publications}"
    )]
    Coordinates { project: String, publications: String },
    #[error("{0}")]
    MavenLocal(String),
    #[error("impossible to publish {artifact} using Ivy repository '{repository}': no artifact pattern defined")]
    Unpatterned { artifact: String, repository: String },
    #[error("Invalid publication '{publication}': {reason}")]
    Invalid { publication: String, reason: Reason },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    ArtifactId,
    GroupId,
    Version,
    Extension,
    Classifier,
    Organisation,
    ModuleName,
    Revision,
    ArtifactName,
    ArtifactType,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ArtifactId => ARTIFACT_ID,
            Self::GroupId => GROUP_ID,
            Self::Version => VERSION_FIELD,
            Self::Extension => EXTENSION_FIELD,
            Self::Classifier => CLASSIFIER_FIELD,
            Self::Organisation => ORGANISATION_FIELD,
            Self::ModuleName => MODULE_NAME_FIELD,
            Self::Revision => REVISION_FIELD,
            Self::ArtifactName => ARTIFACT_NAME_FIELD,
            Self::ArtifactType => ARTIFACT_TYPE_FIELD,
        })
    }
}

#[derive(Debug, Error)]
pub enum Reason {
    #[error("{0} cannot be empty.")]
    Empty(Field),
    #[error("{0} cannot be an empty string. Use null instead.")]
    Blank(Field),
    #[error("{field} ({value}) is not a valid Maven identifier ({IDENTIFIER_PATTERN}).")]
    Identifier { field: Field, value: String },
    #[error("{field} cannot contain ISO control character '\\u{code:04x}'.")]
    Control { field: Field, code: u32 },
    #[error("{field} cannot contain '{character}'.")]
    Character { field: Field, character: char },
    #[error("artifact file does not exist: '{}'", .0.display())]
    Missing(PathBuf),
    #[error("artifact file is a directory: '{}'", .0.display())]
    Directory(PathBuf),
    #[error("multiple artifacts with the identical {0}.")]
    Duplicate(String),
}
