mod config;
mod error;
mod fingerprint;
mod key;
mod reason;
mod record;

use std::{
    fmt,
    fs::{self, File},
    io::{self, BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
};

use itertools::Itertools;
use raddle_console::{LogLevel, Output, Target};
use raddle_model::{Build, ProjectId, Projects, STATE_DIR};
use raddle_plan::{ExecutionPlan, PlanError};
use raddle_text::capitalized;

use config::{
    ACTION, CACHE_DIR, FINGERPRINT_FILE, KEY_NAME, LOCK_FILE, REFRESH_FLAG, REUSED, REUSING, STORED, TASK_SEPARATOR,
    TEMPORARY_EXTENSION, UPDATE_LOCKS_FLAG, WORK_FILE, WRITE_LOCKS_FLAG,
};
pub use error::CacheError;
use fingerprint::Checked;

#[derive(Debug, Clone, Copy)]
pub struct Request<'r> {
    pub current: ProjectId,
    pub tasks: &'r [String],
    pub excluded: &'r [String],
}

#[derive(Debug)]
pub struct Probed<'w> {
    dir: PathBuf,
    hit: Option<ExecutionPlan<'w>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheAction {
    Load,
    Store,
}

impl fmt::Display for CacheAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Load => REUSED,
            Self::Store => STORED,
        })
    }
}

impl<'w> Probed<'w> {
    pub fn plan(
        self,
        build: &Build,
        calculate: impl FnOnce() -> Result<ExecutionPlan<'w>, PlanError>,
    ) -> Result<(ExecutionPlan<'w>, CacheAction), CacheError> {
        if let Some(plan) = self.hit {
            return Ok((plan, CacheAction::Load));
        }
        let plan = calculate()?;
        store(&self.dir, build, &plan)?;
        Ok((plan, CacheAction::Store))
    }
}

pub fn probe<'w>(
    build: &Build,
    request: Request<'_>,
    work: &'w mut Vec<u8>,
    output: &mut Output<'_>,
) -> Result<Probed<'w>, CacheError> {
    let root = build.projects().dir(Projects::ROOT);
    let dir = root
        .join(STATE_DIR)
        .join(CACHE_DIR)
        .join(key::key(build, request).to_hex().as_str());
    let action = capitalized(ACTION);
    let shown = output.shows(LogLevel::Lifecycle);
    let mut console = |message: fmt::Arguments<'_>| {
        if shown {
            writeln!(output.sink(Target::Out), "{message}").map_err(CacheError::Console)
        } else {
            Ok(())
        }
    };
    if let Some(flag) = blocker(build) {
        console(format_args!(
            "{action} as configuration cache cannot be reused due to {flag}"
        ))?;
        return Ok(Probed { dir, hit: None });
    }
    let _lock = dir.is_dir().then(|| locked(&dir, File::lock_shared)).transpose()?;
    let stored = read(&dir.join(FINGERPRINT_FILE))?;
    let checked = stored
        .as_deref()
        .map_or(Checked::Unknown, |bytes| fingerprint::check(bytes, build));
    if let Checked::Valid = checked
        && let Some(bytes) = read(&dir.join(WORK_FILE))?
    {
        *work = bytes;
        let work: &'w [u8] = work;
        if let Ok(plan) = postcard::from_bytes(work) {
            console(format_args!("{REUSING}"))?;
            return Ok(Probed { dir, hit: Some(plan) });
        }
    }
    match checked {
        Checked::Invalid(reason) => console(format_args!(
            "{action} as configuration cache cannot be reused because {}.",
            reason.display(root)
        ))?,
        Checked::Valid | Checked::Unknown => console(format_args!(
            "{action} as no cached configuration is available for {KEY_NAME} {}",
            request.tasks.iter().format(TASK_SEPARATOR)
        ))?,
    }
    Ok(Probed { dir, hit: None })
}

fn blocker(build: &Build) -> Option<&'static str> {
    let properties = build.properties();
    let writes = properties.writes();
    [
        (properties.network().refresh, REFRESH_FLAG),
        (writes.locks && writes.updates.is_empty(), WRITE_LOCKS_FLAG),
        (!writes.updates.is_empty(), UPDATE_LOCKS_FLAG),
    ]
    .into_iter()
    .find_map(|(set, flag)| set.then_some(flag))
}

fn store(dir: &Path, build: &Build, plan: &ExecutionPlan<'_>) -> Result<(), CacheError> {
    fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
    let _lock = locked(dir, File::lock)?;
    let fingerprint = dir.join(FINGERPRINT_FILE);
    match fs::remove_file(&fingerprint) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(io_error(&fingerprint, error)),
        _ => Ok(()),
    }?;
    write(&dir.join(WORK_FILE), |out| postcard::to_io(plan, out))?;
    write(&fingerprint, |out| fingerprint::write(out, build))
}

fn locked(dir: &Path, lock: fn(&File) -> io::Result<()>) -> Result<File, CacheError> {
    let path = dir.join(LOCK_FILE);
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .and_then(|file| lock(&file).map(|()| file))
        .map_err(|source| io_error(&path, source))
}

fn write(
    path: &Path,
    contents: impl FnOnce(BufWriter<File>) -> postcard::Result<BufWriter<File>>,
) -> Result<(), CacheError> {
    let temporary = path.with_extension(TEMPORARY_EXTENSION);
    let file = File::create(&temporary).map_err(|source| io_error(&temporary, source))?;
    contents(BufWriter::new(file))?
        .into_inner()
        .map_err(|error| io_error(&temporary, error.into_error()))
        .and_then(|file| file.sync_all().map_err(|source| io_error(&temporary, source)))?;
    fs::rename(&temporary, path).map_err(|source| io_error(path, source))
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, CacheError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(io_error(path, source)),
    }
}

fn io_error(path: &Path, source: io::Error) -> CacheError {
    CacheError::Io {
        path: path.to_path_buf(),
        source,
    }
}
