use std::{io, path::PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CopyError {
    #[error("Could not copy file '{}' to '{}'.", .from.display(), .to.display())]
    Copy {
        from: PathBuf,
        to: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Entry {entry} is a duplicate but no duplicate handling strategy has been set.")]
    Duplicate { entry: String },
    #[error("Could not add file '{}' to ZIP '{}'.", .file.display(), .archive.display())]
    Zip {
        file: PathBuf,
        archive: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not create ZIP '{}'.", .archive.display())]
    ZipCreate {
        archive: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not add file '{}' to TAR '{}'.", .file.display(), .archive.display())]
    Tar {
        file: PathBuf,
        archive: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not create TAR '{}'.", .archive.display())]
    TarCreate {
        archive: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Io(io::Error),
    #[error("Could not read '{}'.", .path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Unable to delete {} '{}'", if *.directory { "directory" } else { "file" }, .path.display())]
    Remove {
        path: PathBuf,
        directory: bool,
        #[source]
        source: io::Error,
    },
    #[error("Could not list directory {}", .path.display())]
    List {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "The specified installation directory '{}' is neither empty nor does it contain an installation for '{application}'.\nIf you really want to install to this directory, delete it and run the install task again.\nAlternatively, choose a different installation directory.",
        .destination.display()
    )]
    Overwrite { destination: PathBuf, application: String },
}
