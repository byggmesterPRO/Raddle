use std::{fmt::Display, io::Write, path::Path};

use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use raddle_deps::Session;
use raddle_model::{Action, Build, Path as TaskPath, TaskId, TaskSpec};
use raddle_plan::NodeId;

use super::{
    LogLevel, Outcome, TaskFailure,
    history::{Entry, Files, Record},
};

#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub(super) node: NodeId,
    pub(super) task: TaskId,
    pub(super) action: &'a Action,
    pub(super) previous: Option<&'a Record>,
    pub(super) rerun: bool,
}

pub struct TaskRun<'a> {
    pub(super) node: NodeId,
    pub(super) task: &'a TaskPath,
    pub(super) dir: &'a Path,
    pub(super) spec: &'a TaskSpec,
    pub(super) action: &'a Action,
    pub(super) build: &'a Build,
    pub(super) session: &'a Session,
    pub(super) previous: Option<&'a Record>,
}

#[derive(Clone, Copy)]
pub struct Shared<'p, 'a> {
    pub(super) messages: &'p Sender<Message<'a>>,
    pub(super) recycled: &'p Receiver<Vec<u8>>,
    pub(super) files: &'p Mutex<Files>,
    pub(super) session: &'p Session,
    pub(super) cache: Option<&'p Path>,
    pub(super) state: &'p Path,
    pub(super) level: LogLevel,
}

pub enum Message<'a> {
    Output(Chunk),
    Timeout(NodeId),
    Done(Done<'a>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

pub struct Chunk {
    pub(super) node: NodeId,
    pub(super) stream: Stream,
    pub(super) bytes: Vec<u8>,
}

pub struct Done<'a> {
    pub(super) node: NodeId,
    pub(super) result: Result<Execution, TaskFailure<'a>>,
}

impl Shared<'_, '_> {
    pub(super) fn info(self, node: NodeId, message: impl Display) {
        if !self.level.shows(LogLevel::Info) {
            return;
        }
        let mut bytes = self.recycled.try_recv().unwrap_or_default();
        bytes.clear();
        if writeln!(bytes, "{message}").is_ok() {
            let chunk = Chunk {
                node,
                stream: Stream::Out,
                bytes,
            };
            self.messages.send(Message::Output(chunk)).unwrap_or_else(drop);
        }
    }
}

pub struct Execution {
    pub(super) outcome: Outcome,
    pub(super) entry: Entry,
}
