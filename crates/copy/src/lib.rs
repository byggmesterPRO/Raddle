mod archive;
mod config;
mod descriptor;
mod directory;
mod error;
mod spec;
mod walk;

use std::path::{Path, PathBuf};

pub use config::LIB_DIRECTORY;
pub use descriptor::Descriptor;
pub use directory::{guard, remove};
pub use error::CopyError;
pub use spec::{Contents, Permissions, PermissionsError, Select, Spec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Copy,
    Sync,
    Zip,
    Tar,
    Jar,
    War,
    Ear,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Copy,
        Self::Sync,
        Self::Zip,
        Self::Tar,
        Self::Jar,
        Self::War,
        Self::Ear,
    ];
}

pub fn copy<'s, E: From<CopyError>>(
    (kind, descriptor): (Kind, Option<&Descriptor>),
    destination: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
) -> Result<bool, E> {
    match kind {
        Kind::Copy => directory::copy(destination, specs),
        Kind::Sync => directory::sync(destination, specs),
        Kind::Zip => archive::zip(destination, specs, (false, None)),
        Kind::Jar | Kind::War | Kind::Ear => archive::zip(destination, specs, (true, descriptor)),
        Kind::Tar => archive::tar(destination, specs),
    }
}
