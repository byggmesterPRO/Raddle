mod action;
mod cache;
mod config;
mod console;
mod error;
mod fingerprint;
mod history;
mod job;
mod jvm;
mod operations;
mod outcome;
mod readiness;
mod schedule;

use std::{
    borrow::Cow,
    io::{self, Write},
    num::NonZeroUsize,
    path::Path,
};

use parking_lot::Mutex;
use raddle_console::{Event, LogLevel, Output, Style};
use raddle_model::{Build, Projects, STATE_DIR};
use raddle_plan::ExecutionPlan;

use error::Warning;
pub use error::{ActionError, BuildFailure, Exited, HistoryError, Stalled, TaskFailure};
use history::{Entry, Files, History};
pub use outcome::{Listener, Outcome, Reads, Summary};

#[derive(Debug, Clone, Copy)]
pub struct Options<'c> {
    pub workers: NonZeroUsize,
    pub keep_going: bool,
    pub rerun: bool,
    pub build_cache: Option<&'c Path>,
    /// Whether the Java compiler keeps running after the build, like gradle's daemon and its compiler workers.
    pub daemon: bool,
}

pub fn execute<'a>(
    build: &'a Build,
    plan: &ExecutionPlan<'_>,
    options: Options<'_>,
    output: &mut Output<'_>,
    listener: Listener<'_>,
) -> Result<Summary<'a>, HistoryError> {
    execute_reading(build, plan, options, (output, listener), None)
}

/// Executes the plan, and keeps what its tasks read when there are `reads` to keep it in.
pub fn execute_reading<'a>(
    build: &'a Build,
    plan: &ExecutionPlan<'_>,
    options: Options<'_>,
    (output, listener): (&mut Output<'_>, Listener<'_>),
    reads: Option<&Mutex<Reads>>,
) -> Result<Summary<'a>, HistoryError> {
    let root = build.projects().dir(Projects::ROOT);
    let (History { mut tasks, files }, reset) = history::load(root)?;
    let files = Mutex::new(files);
    let session = raddle_deps::Session::default();
    let state = root.join(STATE_DIR);
    let (summary, records) = schedule::run(
        build,
        plan,
        options,
        &tasks,
        (&files, &session, reads),
        &state,
        (output, listener),
    );
    let path = |task| AsRef::<str>::as_ref(build.tasks().path(task));
    let mut saved = build
        .tasks()
        .ids()
        .filter_map(|task| tasks.remove_entry(path(task)))
        .collect::<history::Tasks>();
    plan.tasks().iter().zip(records).for_each(|(&task, entry)| match entry {
        Entry::Kept => {}
        Entry::Forgotten => {
            saved.remove(path(task));
        }
        Entry::Failed => {
            if let Some(record) = saved.get_mut(path(task)) {
                record.fail();
            }
        }
        Entry::Stored(record) => {
            saved.insert(Cow::Borrowed(path(task)), record);
        }
    });
    let history = History {
        tasks: saved,
        files: retained(files.into_inner(), root),
    };
    history::save(root, &history)?;
    let cleanup = options.build_cache.and_then(|cache| {
        cache::prune(cache).err().map(|source| Warning::CacheCleanup {
            path: cache.to_path_buf(),
            source,
        })
    });
    Ok(summary.with_warnings(reset.then_some(Warning::HistoryReset).into_iter().chain(cleanup)))
}

pub fn dry_run(build: &Build, plan: &ExecutionPlan<'_>, output: &mut Output<'_>) -> io::Result<()> {
    if !output.shows(LogLevel::Lifecycle) {
        return Ok(());
    }
    let mut out = output.sink(Event::DRY_RUN);
    plan.tasks().iter().try_for_each(|&task| {
        let skipped = out.paint(Style::ProgressStatus, Outcome::Skipped);
        writeln!(out, "{} {skipped}", build.tasks().path(task))
    })
}

fn retained(mut files: Files, root: &Path) -> Files {
    files.retain(|path, _| path.starts_with(root) && path.is_file());
    files
}
