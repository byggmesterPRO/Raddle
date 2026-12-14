use std::{fmt, io, iter, mem};

use blake3::Hash;
use crossbeam_channel::Sender;
use fixedbitset::FixedBitSet;
use itertools::Either;
use raddle_console::{LogLevel, Output, Target};
use raddle_model::{Path, Work};
use raddle_plan::NodeId;
use typed_index_collections::TiVec;

use super::{Outcome, config::MAX_OUT_OF_DATE_MESSAGES, history::Change, job::Chunk};

#[derive(Debug, Clone, Copy)]
pub enum Skip<'r> {
    OnlyIf(&'r str),
    UpToDate,
    NoActions,
    NoSource,
}

#[derive(Debug, Clone, Copy)]
pub enum Log<'r> {
    Skipping(&'r Path, Skip<'r>),
    Cleaned(&'r Path),
    CacheKey(&'r Path, Hash),
    Uncached(&'r Path, [Option<&'static str>; 2]),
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
            Self::Uncached(task, reasons) => {
                write!(f, "Caching disabled for task '{task}' because:")?;
                reasons.iter().flatten().try_for_each(|reason| write!(f, "\n  {reason}"))?;
                writeln!(f)
            }
            Self::Loaded(task, key) => writeln!(f, "Loaded cache entry for task '{task}' with cache key {key}"),
            Self::Stored(task, key) => writeln!(f, "Stored cache entry for task '{task}' with cache key {key}"),
        }
    }
}

pub fn caching(task: &Path, enabled: bool, disabled: Option<&'static str>, outputs: bool) -> Option<Log<'_>> {
    let reason = disabled
        .or((!outputs).then_some("No outputs declared"))
        .filter(|_| enabled || outputs);
    (!enabled || reason.is_some())
        .then_some(Log::Uncached(task, [(!enabled).then_some("Build cache is disabled"), reason]))
}

pub fn stale<'r>(task: &'r Path, changes: impl Iterator<Item = Change<'r>> + Clone) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        write!(f, "Task '{task}' is not up-to-date because:")?;
        changes
            .clone()
            .take(MAX_OUT_OF_DATE_MESSAGES)
            .try_for_each(|change| write!(f, "\n  {change}"))?;
        if changes.clone().nth(MAX_OUT_OF_DATE_MESSAGES).is_some() {
            f.write_str("\n  and more...")?;
        }
        writeln!(f)
    })
}

pub fn untracked<'r>(task: &'r Path, work: Work<'_>, enabled: bool) -> Option<impl fmt::Display + 'r> {
    match work {
        Work::Lifecycle => Some(Either::Left(Log::Skipping(task, Skip::NoActions))),
        Work::Builtin(builtin) => Some(Either::Right(fmt::from_fn(move |f| {
            let uncached = caching(task, enabled, Some(builtin.caching_disabled()), false);
            write!(f, "{}", uncached.map_or(Either::Left(""), Either::Right))?;
            write!(f, "{}", stale(task, iter::once(Change::NoOutputs)))
        }))),
        Work::Action(_) | Work::Invalid(_) => None,
    }
}

pub struct Console<'c, 'w> {
    output: &'c mut Output<'w>,
    closed: bool,
    owner: Option<NodeId>,
    announced: FixedBitSet,
    buffered: TiVec<NodeId, Vec<Chunk>>,
    recycle: Sender<Vec<u8>>,
}

impl<'c, 'w> Console<'c, 'w> {
    pub fn new(output: &'c mut Output<'w>, nodes: usize, recycle: Sender<Vec<u8>>) -> Self {
        Self {
            output,
            closed: false,
            owner: None,
            announced: FixedBitSet::with_capacity(nodes),
            buffered: (0..nodes).map(|_| Vec::new()).collect(),
            recycle,
        }
    }

    pub fn output(&mut self, chunk: Chunk, task: &Path, solo: bool) {
        let node = chunk.node;
        if self.owner == Some(node) || (self.owner.is_none() && solo) {
            self.owner = Some(node);
            self.announce(node, task, Outcome::Executed, true);
            self.flush(node);
            self.write(chunk);
        } else {
            self.buffered[node].push(chunk);
        }
    }

    pub fn log(&mut self, chunk: Chunk) {
        if self.owner == Some(chunk.node) {
            self.write(chunk);
        } else {
            self.buffered[chunk.node].push(chunk);
        }
    }

    pub fn finish(&mut self, node: NodeId, task: &Path, outcome: Outcome, report: Option<impl fmt::Display>) {
        if self.owner == Some(node) {
            self.owner = None;
        }
        let content = report.is_some() || !self.buffered[node].is_empty();
        self.announce(node, task, outcome, content);
        self.flush(node);
        if let Some(report) = report {
            self.attempt(|output| write!(output.sink(Target::Out), "{report}"));
        }
    }

    pub fn skip(&mut self, node: NodeId, task: &Path, reason: &str) {
        let skipping = self
            .output
            .shows(LogLevel::Info)
            .then_some(Log::Skipping(task, Skip::OnlyIf(reason)));
        self.finish(node, task, Outcome::Skipped, skipping);
    }

    pub fn warn(&mut self, message: fmt::Arguments<'_>) {
        if self.output.shows(LogLevel::Lifecycle) {
            self.attempt(|output| writeln!(output.sink(Target::Out), "{message}"));
        }
    }

    fn announce(&mut self, node: NodeId, task: &Path, outcome: Outcome, content: bool) {
        let first = !self.announced.put(node.into());
        let failed = outcome == Outcome::Failed;
        let shown = if first {
            content || failed || self.output.is_verbose()
        } else {
            outcome != Outcome::Executed
        };
        if shown && self.output.shows(LogLevel::Lifecycle) {
            let status = (outcome != Outcome::Executed).then_some(outcome);
            self.attempt(|output| output.header(format_args!("Task {task}"), status, failed, content));
        }
    }

    fn flush(&mut self, node: NodeId) {
        let mut chunks = mem::take(&mut self.buffered[node]);
        chunks.drain(..).for_each(|chunk| self.write(chunk));
        self.buffered[node] = chunks;
    }

    fn write(&mut self, chunk: Chunk) {
        self.attempt(|output| output.emit(chunk.stream, &chunk.bytes));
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
    use std::iter;

    use raddle_model::Path;

    use super::{Change, Log, Skip, caching, stale};

    #[test]
    fn task_execution_messages_match_gradle() {
        let task = Path::parse(":x").expect("task path parses");
        let changes = [Change::Failed, Change::NoHistory, Change::RerunTasks, Change::UpToDateWhen];
        let out = [
            Log::Skipping(&task, Skip::OnlyIf("Task is enabled")).to_string(),
            Log::Skipping(&task, Skip::UpToDate).to_string(),
            caching(&task, false, Some("Not worth caching"), true).map(|log| log.to_string()).unwrap_or_default(),
            caching(&task, true, None, false).map(|log| log.to_string()).unwrap_or_default(),
            stale(&task, iter::once(Change::Actions(&task))).to_string(),
            stale(&task, changes.into_iter()).to_string(),
        ];
        assert_eq!(
            out,
            [
                "Skipping task ':x' as task onlyIf 'Task is enabled' is false.\n",
                "Skipping task ':x' as it is up-to-date.\n",
                "Caching disabled for task ':x' because:\n  Build cache is disabled\n  Not worth caching\n",
                "Caching disabled for task ':x' because:\n  No outputs declared\n",
                "Task ':x' is not up-to-date because:\n  One or more additional actions for task ':x' have changed.\n",
                "Task ':x' is not up-to-date because:\n  Task has failed previously.\n  No history is available.\n  \
                 Executed with '--rerun-tasks'.\n  and more...\n",
            ]
        );
    }
}
