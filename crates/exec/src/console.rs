use std::{
    fmt,
    io::{self, Write},
    mem,
};

use blake3::Hash;
use crossbeam_channel::Sender;
use fixedbitset::FixedBitSet;
use itertools::Either;
use raddle_console::{Event, LogLevel, Output, Progress, Status};
use raddle_model::{Path, Work};
use raddle_plan::NodeId;
use typed_index_collections::TiVec;

use super::{
    Listener, Outcome,
    history::{Change, Changes},
    job::Chunk,
};

#[derive(Debug, Clone, Copy)]
pub enum Skip<'r> {
    OnlyIf(&'r str),
    UpToDate,
    NoActions,
    NoSource,
}

#[derive(Debug, Clone, Copy)]
pub enum Disabled {
    Build,
    Task(&'static str),
    Both(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub enum Log<'r> {
    Skipping(&'r Path, Skip<'r>),
    Cleaned(&'r Path),
    CacheKey(&'r Path, Hash),
    Uncached(&'r Path, Disabled),
    Loaded(&'r Path, Hash),
    Stored(&'r Path, Hash),
}

impl fmt::Display for Log<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Skipping(task, skip) => {
                write!(f, "Skipping task '{task}' as ")?;
                match skip {
                    Skip::OnlyIf(spec) => writeln!(f, "task onlyIf '{spec}' is false."),
                    Skip::UpToDate => writeln!(f, "it is up-to-date."),
                    Skip::NoActions => writeln!(f, "it has no actions."),
                    Skip::NoSource => writeln!(f, "it has no source files and no previous output files."),
                }
            }
            Self::Cleaned(task) => writeln!(f, "Cleaned previous output of task '{task}' as it has no source files."),
            Self::CacheKey(task, key) => writeln!(f, "Build cache key for task '{task}' is {key}"),
            Self::Uncached(task, disabled) => {
                write!(f, "Caching disabled for task '{task}' because:")?;
                match disabled {
                    Disabled::Build => writeln!(f, "\n  Build cache is disabled"),
                    Disabled::Task(reason) => writeln!(f, "\n  {reason}"),
                    Disabled::Both(reason) => writeln!(f, "\n  Build cache is disabled\n  {reason}"),
                }
            }
            Self::Loaded(task, key) => writeln!(f, "Loaded cache entry for task '{task}' with cache key {key}"),
            Self::Stored(task, key) => writeln!(f, "Stored cache entry for task '{task}' with cache key {key}"),
        }
    }
}

pub fn level(output: &Output<'_>) -> LogLevel {
    LogLevel::ALL
        .into_iter()
        .find(|&level| output.shows(level))
        .unwrap_or(LogLevel::Quiet)
}

pub fn caching<'a>(task: &'a Path, enabled: bool, disabled: Option<&'static str>, outputs: bool) -> Option<Log<'a>> {
    let reason = disabled
        .or_else(|| (!outputs).then_some("No outputs declared"))
        .filter(|_| enabled || outputs);
    let disabled = match (enabled, reason) {
        (true, None) => return None,
        (true, Some(reason)) => Disabled::Task(reason),
        (false, None) => Disabled::Build,
        (false, Some(reason)) => Disabled::Both(reason),
    };
    Some(Log::Uncached(task, disabled))
}

pub fn stale<'r>(task: &'r Path, changes: &'r Changes<'r>) -> impl fmt::Display {
    fmt::from_fn(move |f| writeln!(f, "Task '{task}' is not up-to-date because:{changes}"))
}

pub fn untracked<'r>(task: &'r Path, work: Work<'_>, enabled: bool) -> Option<impl fmt::Display + 'r> {
    match work {
        Work::Lifecycle => Some(Either::Left(Log::Skipping(task, Skip::NoActions))),
        Work::Builtin(builtin) => Some(Either::Right(fmt::from_fn(move |f| {
            let (disabled, untracked) = builtin.uncached();
            let uncached = caching(task, enabled, Some(disabled), false);
            let changes = Changes::from(untracked.map_or(Change::NoOutputs, Change::Untracked));
            write!(f, "{}", uncached.map_or(Either::Left(""), Either::Right))?;
            write!(f, "{}", stale(task, &changes))
        }))),
        Work::Action(_) | Work::Invalid(_) => None,
    }
}

pub struct Console<'c, 'w> {
    output: &'c mut Output<'w>,
    listener: Listener<'c>,
    closed: bool,
    owner: Option<NodeId>,
    announced: FixedBitSet,
    buffered: TiVec<NodeId, Vec<Chunk>>,
    recycle: Sender<Vec<u8>>,
    progress: Progress<&'c Path>,
}

impl<'c, 'w> Console<'c, 'w> {
    pub fn new(
        (output, listener): (&'c mut Output<'w>, Listener<'c>),
        (nodes, tasks, workers): (usize, usize, usize),
        recycle: Sender<Vec<u8>>,
    ) -> Self {
        Self {
            output,
            listener,
            closed: false,
            owner: None,
            announced: FixedBitSet::with_capacity(nodes),
            buffered: (0..nodes).map(|_| Vec::new()).collect(),
            recycle,
            progress: Progress::new(tasks, workers),
        }
    }

    pub fn start(&mut self, task: &'c Path) {
        (self.listener)(task, None);
        self.progress.start(task);
        self.redraw();
    }

    pub fn redraw(&mut self) {
        let Self {
            output,
            closed,
            progress,
            ..
        } = self;
        if !*closed {
            *closed = output.draw(progress).is_err();
        }
    }

    pub fn clear(&mut self) {
        self.progress.close();
        self.redraw();
    }

    pub fn output(&mut self, chunk: Chunk, task: &Path, solo: bool) {
        let node = chunk.node;
        if self.owner == Some(node) || (self.owner.is_none() && solo) {
            self.owner = Some(node);
            self.announce(node, task, Outcome::Executed, true);
            self.flush(node);
            self.write(chunk);
            self.redraw();
        } else {
            self.buffered[node].push(chunk);
        }
    }

    pub fn log(&mut self, chunk: Chunk) {
        if self.owner == Some(chunk.node) {
            self.write(chunk);
            self.redraw();
        } else {
            self.buffered[chunk.node].push(chunk);
        }
    }

    pub fn finish(&mut self, node: NodeId, task: &'c Path, outcome: Outcome, report: Option<impl fmt::Display>) {
        if self.owner == Some(node) {
            self.owner = None;
        }
        let content = report.is_some() || !self.buffered[node].is_empty();
        self.announce(node, task, outcome, content);
        self.flush(node);
        if let Some(report) = report {
            self.attempt(|output| write!(output.sink(Event::task(LogLevel::Quiet)), "{report}"));
        }
        (self.listener)(task, Some(outcome));
        self.progress.finish(task, outcome == Outcome::Failed);
        self.redraw();
    }

    pub fn skip(&mut self, node: NodeId, task: &'c Path, reason: &str) {
        let skipping = self
            .output
            .shows(LogLevel::Info)
            .then_some(Log::Skipping(task, Skip::OnlyIf(reason)));
        self.finish(node, task, Outcome::Skipped, skipping);
    }

    pub fn warn(&mut self, message: fmt::Arguments<'_>) {
        if self.output.shows(LogLevel::Lifecycle) {
            self.attempt(|output| writeln!(output.sink(Event::TIMEOUT), "{message}"));
            self.redraw();
        }
    }

    fn announce(&mut self, node: NodeId, task: &Path, outcome: Outcome, content: bool) {
        let first = !self.announced.put(node.into());
        let status = match outcome {
            Outcome::Executed => Status::Plain,
            Outcome::Failed => Status::Failed(outcome),
            Outcome::FromCache | Outcome::UpToDate | Outcome::Skipped | Outcome::NoSource => Status::Outcome(outcome),
        };
        let shown = if first {
            content || matches!(status, Status::Failed(_)) || self.output.is_verbose()
        } else {
            status != Status::Plain
        };
        if shown && self.output.shows(LogLevel::Lifecycle) {
            self.attempt(|output| output.header(Event::HEADER, format_args!("Task {task}"), status, content));
        }
    }

    fn flush(&mut self, node: NodeId) {
        let mut chunks = mem::take(&mut self.buffered[node]);
        chunks.drain(..).for_each(|chunk| self.write(chunk));
        self.buffered[node] = chunks;
    }

    fn write(&mut self, chunk: Chunk) {
        self.attempt(|output| output.emit(chunk.event, &chunk.bytes));
        self.recycle.try_send(chunk.bytes).unwrap_or_else(drop);
    }

    fn attempt(&mut self, write: impl FnOnce(&mut Output<'w>) -> io::Result<()>) {
        if !self.closed {
            self.closed = write(&mut *self.output).is_err();
        }
    }
}

#[cfg(test)]
mod tests {
    use raddle_model::Path;

    use super::{Change, Changes, Log, Skip, caching, stale};

    #[test]
    fn task_execution_messages_match_gradle() {
        let task = Path::parse(":x").expect("task path parses");
        let (actions, untracked) = (
            Changes::from(Change::Actions(&task)),
            Changes::from(Change::Untracked("Uses the whole project state as an input")),
        );
        let out = [
            Log::Skipping(&task, Skip::OnlyIf("Task is enabled")).to_string(),
            Log::Skipping(&task, Skip::UpToDate).to_string(),
            caching(&task, false, Some("Not worth caching"), true).map_or_else(String::new, |log| log.to_string()),
            caching(&task, true, None, false).map_or_else(String::new, |log| log.to_string()),
            stale(&task, &actions).to_string(),
            stale(&task, &untracked).to_string(),
        ];
        assert_eq!(
            out,
            [
                "Skipping task ':x' as task onlyIf 'Task is enabled' is false.\n",
                "Skipping task ':x' as it is up-to-date.\n",
                "Caching disabled for task ':x' because:\n  Build cache is disabled\n  Not worth caching\n",
                "Caching disabled for task ':x' because:\n  No outputs declared\n",
                "Task ':x' is not up-to-date because:\n  One or more additional actions for task ':x' have changed.\n",
                "Task ':x' is not up-to-date because:\n  Task is untracked because: Uses the whole project state as an input\n",
            ]
        );
    }
}
