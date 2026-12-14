mod archive;
mod config;
mod directory;
mod error;
mod spec;
mod walk;

use std::path::{Path, PathBuf};

pub use config::LIB_DIRECTORY;
pub use directory::{guard, remove};
pub use error::CopyError;
pub use spec::{Contents, Permissions, PermissionsError, Spec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Sync,
    Zip,
    Tar,
    Jar,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Copy, Self::Sync, Self::Zip, Self::Tar, Self::Jar];
}

pub fn copy<'s, E: From<CopyError>>(
    kind: Kind,
    destination: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
) -> Result<bool, E> {
    match kind {
        Kind::Copy => directory::copy(destination, specs),
        Kind::Sync => directory::sync(destination, specs),
        Kind::Zip => archive::zip(destination, specs, false),
        Kind::Jar => archive::zip(destination, specs, true),
        Kind::Tar => archive::tar(destination, specs),
    }
}
