mod archive;
mod config;
mod directory;
mod error;
mod spec;
mod walk;

use std::path::{Path, PathBuf};

pub use directory::Installation;
pub use error::CopyError;
pub use spec::{Permissions, PermissionsError, Spec, sources};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Sync(Option<Installation>),
    Zip,
    Jar(Option<String>),
    Tar,
}

impl Kind {
    #[must_use]
    pub fn classifier(&self) -> Option<&str> {
        match self {
            Self::Jar(classifier) => classifier.as_deref(),
            Self::Copy | Self::Sync(_) | Self::Zip | Self::Tar => None,
        }
    }
}

pub fn copy<'s, E: From<CopyError>>(
    kind: &Kind,
    destination: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
) -> Result<bool, E> {
    match kind {
        Kind::Copy => directory::copy(destination, specs),
        Kind::Sync(installation) => directory::sync(destination, specs, installation.as_ref()),
        Kind::Zip => archive::zip(destination, specs, false),
        Kind::Jar(_) => archive::zip(destination, specs, true),
        Kind::Tar => archive::tar(destination, specs),
    }
}
