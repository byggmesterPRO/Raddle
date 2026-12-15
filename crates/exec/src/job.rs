use std::{
    fmt,
    io::{self, ErrorKind, Read, Write},
    path::Path,
    process::{Command as Process, Stdio},
    thread::{self, ScopedJoinHandle},
    time::Duration,
};

use command_group::CommandGroup;
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use raddle_console::{Event, LogLevel};
use raddle_deps::Session;
use raddle_java_compiler::Compilers;
use raddle_model::{Action, TaskId};
use raddle_plan::NodeId;
use wait_timeout::ChildExt;

use super::{
    ActionError, Outcome, Reads, TaskFailure,
    config::BUFFER,
    history::{Entry, Files, Record},
};

#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub(super) node: NodeId,
    pub(super) task: TaskId,
    pub(super) action: &'a Action,
    pub(super) previous: Option<&'a Record>,
    pub(super) rerun: bool,
    pub(super) tests: &'a [&'a str],
}

#[derive(Clone, Copy)]
pub struct Shared<'p, 'a> {
    pub(super) messages: &'p Sender<Message<'a>>,
    pub(super) recycled: &'p Receiver<Vec<u8>>,
    pub(super) files: &'p Mutex<Files>,
    pub(super) reads: Option<&'p Mutex<Reads>>,
    pub(super) session: &'p Session,
    pub(super) cache: Option<&'p Path>,
    pub(super) state: &'p Path,
    pub(super) compilers: &'p Compilers<'p>,
    pub(super) rerun_tasks: bool,
    pub(super) level: LogLevel,
}

impl Shared<'_, '_> {
    pub fn log(&self, node: NodeId, message: impl fmt::Display) {
        self.print(node, (Event::task(LogLevel::Info), LogLevel::Info), message);
    }

    pub fn print(&self, node: NodeId, (event, level): (Event, LogLevel), message: impl fmt::Display) {
        if self.level <= level {
            let mut bytes = self.recycled.try_recv().unwrap_or_default();
            bytes.clear();
            write!(bytes, "{message}").unwrap_or_else(drop);
            let chunk = Chunk { node, event, bytes };
            self.messages.send(routed(level, chunk)).unwrap_or_else(drop);
        }
    }
}

impl Shared<'_, '_> {
    pub fn emit(&self, node: NodeId, (event, level): (Event, LogLevel), bytes: Vec<u8>) {
        if self.level <= level && !bytes.is_empty() {
            self.messages
                .send(routed(level, Chunk { node, event, bytes }))
                .unwrap_or_else(drop);
        }
    }
}

fn routed<'a>(level: LogLevel, chunk: Chunk) -> Message<'a> {
    if level <= LogLevel::Info {
        Message::Log(chunk)
    } else {
        Message::Output(chunk)
    }
}

pub enum Message<'a> {
    Output(Chunk),
    Log(Chunk),
    Timeout(NodeId),
    Done(Done<'a>),
}

pub struct Chunk {
    pub(super) node: NodeId,
    pub(super) event: Event,
    pub(super) bytes: Vec<u8>,
}

pub struct Done<'a> {
    pub(super) node: NodeId,
    pub(super) result: Result<Execution, TaskFailure<'a>>,
}

pub struct Execution {
    pub(super) outcome: Outcome,
    pub(super) entry: Entry,
}

pub fn spawn(
    (mut process, program): (Process, &dyn fmt::Display),
    dir: &Path,
    (timeout, node, level): (Option<Duration>, NodeId, LogLevel),
    shared: Shared<'_, '_>,
    failed: impl FnOnce(i32) -> ActionError,
) -> Result<bool, ActionError> {
    let program = || program.to_string();
    let mut child = process
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .group_spawn()
        .map_err(|source| ActionError::Start {
            program: program(),
            source,
        })?;
    let (stdout, stderr) = (child.inner().stdout.take(), child.inner().stderr.take());
    let status = thread::scope(|scope| {
        let stderr = stderr.map(|reader| scope.spawn(move || pump(reader, (Event::STDERR, level), node, shared)));
        let status = match timeout {
            None => stdout
                .map_or(Ok(()), |reader| pump(reader, (Event::STDOUT, level), node, shared))
                .and_then(|()| child.wait())
                .map(Some),
            Some(limit) => {
                let stdout =
                    stdout.map(|reader| scope.spawn(move || pump(reader, (Event::STDOUT, level), node, shared)));
                let status = match child.inner().wait_timeout(limit) {
                    Ok(None) => {
                        shared.messages.send(Message::Timeout(node)).unwrap_or_else(drop);
                        child.kill().and_then(|()| child.wait()).map(|_| None)
                    }
                    status => status,
                };
                status.and_then(|status| join(stdout).map(|()| status))
            }
        };
        status.and_then(|status| join(stderr).map(|()| status))
    })
    .map_err(|source| ActionError::Output {
        program: program(),
        source,
    })?;
    match status {
        Some(status) if status.success() => Ok(true),
        Some(status) => Err(failed(status.code().unwrap_or(-1))),
        None => Err(ActionError::Timeout),
    }
}

fn join(pump: Option<ScopedJoinHandle<'_, io::Result<()>>>) -> io::Result<()> {
    pump.map_or(Ok(()), |pump| {
        pump.join().unwrap_or_else(|_| Err(ErrorKind::BrokenPipe.into()))
    })
}

fn pump(
    mut reader: impl Read,
    (event, level): (Event, LogLevel),
    node: NodeId,
    pipes: Shared<'_, '_>,
) -> io::Result<()> {
    loop {
        let mut bytes = pipes.recycled.try_recv().unwrap_or_else(|_| Vec::with_capacity(BUFFER));
        bytes.resize(BUFFER, 0);
        let read = read(&mut reader, &mut bytes)?;
        if read == 0 {
            return Ok(());
        }
        bytes.truncate(read);
        if pipes.level <= level
            && pipes
                .messages
                .send(routed(level, Chunk { node, event, bytes }))
                .is_err()
        {
            return Ok(());
        }
    }
}

fn read(reader: &mut impl Read, bytes: &mut [u8]) -> io::Result<usize> {
    loop {
        match reader.read(bytes) {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            read => return read,
        }
    }
}
