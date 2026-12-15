mod config;

use std::{
    fs::{self, DirEntry, Metadata},
    io::{self, ErrorKind},
    path::{self as paths, Component, Path, PathBuf},
    time::SystemTime,
};

use glob::Pattern;
use raddle_model::{FilePattern, STATE_DIR};
use serde::{Deserialize, Serialize};

use config::{ANY_DIRECTORIES, GLOB_CHARACTERS, SEGMENTS};

/// The size and modification time a file had when it was hashed: while both still match, so does the hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    len: u64,
    modified: SystemTime,
}

impl Stamp {
    /// # Errors
    /// When the platform keeps no modification time.
    pub fn of(metadata: &Metadata) -> io::Result<Self> {
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified()?,
        })
    }
}

/// A file a walk found, with the stamp its directory entry reported, so it needs no lookup of its own.
pub type Listed = (PathBuf, Stamp);

/// A walk that failed, and where.
pub type Failure = (PathBuf, io::Error);

/// The files a pattern names under `dir`: a path's file, or every file below its directory, or the files a glob
/// matches, entering only the directories its leading segments allow. Raddle's state directory is never listed,
/// and links to directories are not followed.
///
/// # Errors
/// When a directory cannot be listed or the glob is not a valid pattern, with the path that failed.
pub fn files(dir: &Path, pattern: &FilePattern, found: &mut Vec<Listed>) -> Result<(), Failure> {
    let text = pattern.as_ref();
    if pattern.is_path() {
        let path = dir.join(text);
        return match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => Walk::new(dir, &path, None).descend(&path, None, found),
            Ok(metadata) => listed(dir, (path, &metadata), found),
            Err(error) if is_missing(&error) => Ok(()),
            Err(error) => Err((path, error)),
        };
    }
    let (literal, glob) = split(text);
    let base = dir.join(literal);
    let matcher =
        Pattern::new(glob).map_err(|error| (base.join(glob), io::Error::new(ErrorKind::InvalidInput, error)))?;
    Walk::new(dir, &base, Some(&matcher)).descend(&base, Some(glob), found)
}

/// Every file below a directory, but for raddle's state directory in it.
///
/// # Errors
/// When a directory cannot be listed, with the path that failed.
pub fn below(dir: &Path, found: &mut Vec<Listed>) -> Result<(), Failure> {
    Walk::new(dir, dir, None).descend(dir, None, found)
}

/// The directories a pattern starts with, and the glob for what is below them.
fn split(text: &str) -> (&str, &str) {
    let wild = text.find(GLOB_CHARACTERS).unwrap_or(text.len());
    text.split_at(text[..wild].rfind(paths::is_separator).map_or(0, |slash| slash + 1))
}

/// The paths a pattern under a project directory names, by the rules of [`files`] but without asking the file
/// system, so also those of files that are gone.
pub struct Named<'d> {
    dir: &'d Path,
    base: PathBuf,
    glob: Option<Pattern>,
}

impl<'d> Named<'d> {
    /// `None` when the glob is not a valid pattern.
    #[must_use]
    pub fn new(dir: &'d Path, pattern: &FilePattern) -> Option<Self> {
        let text = pattern.as_ref();
        let (literal, glob) = if pattern.is_path() {
            (text, None)
        } else {
            let (literal, glob) = split(text);
            (literal, Some(Pattern::new(glob).ok()?))
        };
        Some(Self {
            dir,
            base: dir.join(literal),
            glob,
        })
    }

    /// The directory the pattern starts in, or the path it is.
    #[must_use]
    pub fn base(&self) -> &Path {
        &self.base
    }

    #[must_use]
    pub fn names(&self, path: &Path) -> bool {
        is_tracked(self.dir, path)
            && path.strip_prefix(&self.base).is_ok_and(|relative| {
                self.glob
                    .as_ref()
                    .is_none_or(|glob| glob.matches_path_with(relative, SEGMENTS))
            })
    }
}

/// One walk: the project directory whose state it keeps out of, the directory matches are relative to, and the
/// glob files must match, if any.
struct Walk<'w> {
    dir: &'w Path,
    base: &'w Path,
    matcher: Option<&'w Pattern>,
}

impl<'w> Walk<'w> {
    const fn new(dir: &'w Path, base: &'w Path, matcher: Option<&'w Pattern>) -> Self {
        Self { dir, base, matcher }
    }

    /// Lists `at`, then enters the subdirectories the glob's next segment allows; `None` enters every one.
    fn descend(&self, at: &Path, rest: Option<&str>, found: &mut Vec<Listed>) -> Result<(), Failure> {
        let entries = match fs::read_dir(at) {
            Err(error) if is_missing(&error) => return Ok(()),
            entries => entries.map_err(|error| (at.to_path_buf(), error))?,
        };
        let (segment, deeper) = rest.map_or((None, None), |rest| {
            let (segment, deeper) = rest.split_once(paths::is_separator).unwrap_or((rest, ""));
            (
                Some(segment),
                Some(if segment == ANY_DIRECTORIES { rest } else { deeper }),
            )
        });
        let entering = segment
            .filter(|segment| *segment != ANY_DIRECTORIES)
            .map(Pattern::new)
            .transpose()
            .map_err(|error| (at.to_path_buf(), io::Error::new(ErrorKind::InvalidInput, error)))?;
        entries.into_iter().try_for_each(|entry| {
            let entry = entry.map_err(|error| (at.to_path_buf(), error))?;
            let path = entry.path();
            let kind = match kind(&entry, &path) {
                Ok(kind) => kind,
                Err(error) => return Err((path, error)),
            };
            match kind {
                Kind::Directory => {
                    let allowed = deeper.is_none_or(|deeper| !deeper.is_empty())
                        && entering.as_ref().is_none_or(|entering| {
                            entering.matches_with(&entry.file_name().to_string_lossy(), SEGMENTS)
                        });
                    if allowed && is_tracked(self.dir, &path) {
                        self.descend(&path, deeper, found)?;
                    }
                    Ok(())
                }
                Kind::File(metadata) => {
                    let relative = path.strip_prefix(self.base).unwrap_or(&path);
                    if self
                        .matcher
                        .is_none_or(|matcher| matcher.matches_path_with(relative, SEGMENTS))
                    {
                        let metadata = metadata.map_or_else(|| entry.metadata(), Ok);
                        match metadata {
                            Ok(metadata) => listed(self.dir, (path, &metadata), found)?,
                            Err(error) if is_missing(&error) => {}
                            Err(error) => return Err((path, error)),
                        }
                    }
                    Ok(())
                }
                Kind::Other => Ok(()),
            }
        })
    }
}

/// What an entry is, from the type the listing reports; a link to a file is followed, a link to a directory is not.
enum Kind {
    Directory,
    File(Option<Metadata>),
    Other,
}

fn kind(entry: &DirEntry, path: &Path) -> io::Result<Kind> {
    let kind = match entry.file_type() {
        Err(error) if is_missing(&error) => return Ok(Kind::Other),
        kind => kind?,
    };
    Ok(if kind.is_dir() {
        Kind::Directory
    } else if kind.is_file() {
        Kind::File(None)
    } else if kind.is_symlink() {
        match fs::metadata(path) {
            Ok(target) if target.is_file() => Kind::File(Some(target)),
            Ok(_) => Kind::Other,
            Err(error) if is_missing(&error) => Kind::Other,
            Err(error) => return Err(error),
        }
    } else {
        Kind::Other
    })
}

fn listed(dir: &Path, (path, metadata): (PathBuf, &Metadata), found: &mut Vec<Listed>) -> Result<(), Failure> {
    if is_tracked(dir, &path) {
        match Stamp::of(metadata) {
            Ok(stamp) => found.push((path, stamp)),
            Err(error) => return Err((path, error)),
        }
    }
    Ok(())
}

fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

fn is_tracked(dir: &Path, path: &Path) -> bool {
    path.strip_prefix(dir).map_or(true, |relative| {
        relative.components().next() != Some(Component::Normal(STATE_DIR.as_ref()))
    })
}
