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
use raddle_exec::STATE_DIR;
use raddle_model::{Build, ProjectId, Projects};
use raddle_plan::{ExecutionPlan, PlanError};
use raddle_text::capitalized;

use config::{
    ACTION, CACHE_DIR, FINGERPRINT_FILE, KEY_NAME, REFRESH_FLAG, REUSED, REUSING, STORED, TASK_SEPARATOR,
    UPDATE_LOCKS_FLAG, WORK_FILE, WRITE_LOCKS_FLAG,
};
pub use error::CacheError;

#[derive(Debug, Clone, Copy)]
pub struct Request<'r> {
    pub current: ProjectId,
    pub tasks: &'r [String],
    pub excluded: &'r [String],
}

#[derive(Debug)]
pub enum Probed<'b> {
    Hit(Vec<u8>),
    Miss { dir: PathBuf, build: &'b Build },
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

impl Probed<'_> {
    pub fn plan<'p>(
        &'p self,
        calculate: impl FnOnce() -> Result<ExecutionPlan<'p>, PlanError>,
    ) -> Result<(ExecutionPlan<'p>, CacheAction), CacheError> {
        match self {
            Self::Hit(work) => Ok((postcard::from_bytes(work)?, CacheAction::Load)),
            Self::Miss { dir, build } => {
                let plan = calculate()?;
                store(dir, build, &plan)?;
                Ok((plan, CacheAction::Store))
            }
        }
    }
}

pub fn probe<'b>(build: &'b Build, request: Request<'_>, mut out: impl Write) -> Result<Probed<'b>, CacheError> {
    let root = build.projects().dir(Projects::ROOT);
    let dir = root
        .join(STATE_DIR)
        .join(CACHE_DIR)
        .join(key::key(build, request).to_hex().as_str());
    let action = capitalized(ACTION);
    let console = |written: io::Result<()>| written.map_err(CacheError::Console);
    if let Some(flag) = blocker(build) {
        console(writeln!(out, "{action} as configuration cache cannot be reused due to {flag}"))?;
        return Ok(Probed::Miss { dir, build });
    }
    let stored = read(&dir.join(FINGERPRINT_FILE))?;
    let checked = stored
        .as_deref()
        .and_then(|bytes| fingerprint::check(bytes, build).ok());
    let work = match checked {
        Some(None) => read(&dir.join(WORK_FILE))?,
        _ => None,
    };
    match (checked, work) {
        (Some(None), Some(work)) => {
            console(writeln!(out, "{REUSING}"))?;
            return Ok(Probed::Hit(work));
        }
        (Some(Some(reason)), _) => console(writeln!(
            out,
            "{action} as configuration cache cannot be reused because {}.",
            reason.display(root)
        ))?,
        _ => console(writeln!(
            out,
            "{action} as no cached configuration is available for {KEY_NAME} {}",
            request.tasks.iter().format(TASK_SEPARATOR)
        ))?,
    }
    Ok(Probed::Miss { dir, build })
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
    write(&dir.join(WORK_FILE), |out| postcard::to_io(plan, out))?;
    write(&dir.join(FINGERPRINT_FILE), |out| fingerprint::write(out, build))
}

fn write(
    path: &Path,
    contents: impl FnOnce(BufWriter<File>) -> postcard::Result<BufWriter<File>>,
) -> Result<(), CacheError> {
    let file = File::create(path).map_err(|source| io_error(path, source))?;
    contents(BufWriter::new(file))?
        .flush()
        .map_err(|source| io_error(path, source))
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
