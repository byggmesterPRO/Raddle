use std::{
    borrow::Cow,
    panic::{self, AssertUnwindSafe},
    path::Path,
    process::Command as Process,
};

use blake3::Hash;
use crossbeam_channel::Receiver;
use raddle_console::LogLevel;
use raddle_deps::Session;
use raddle_model::{Action, Build, Path as TaskPath, ProjectId, StartScripts, TaskId, TaskSpec};
use raddle_plan::{Invocation, NodeId};

use super::{
    ActionError, Exited, Outcome, TaskFailure, cache,
    console::{self, Log, Skip},
    fingerprint,
    history::{Change, Changes, Entry, Record, Snapshot},
    job::{self, Done, Execution, Job, Message, Shared},
    jvm::{compile, development, javadoc, launch, scripts, test},
    operations,
};

enum Check {
    NoSource,
    UpToDate,
    Stale(Snapshot, Hash),
}

#[derive(Clone, Copy)]
struct TaskRun<'a> {
    node: NodeId,
    id: TaskId,
    task: &'a TaskPath,
    dir: &'a Path,
    spec: &'a TaskSpec,
    action: &'a Action,
    build: &'a Build,
    session: &'a Session,
    previous: Option<&'a Record>,
    tests: &'a [&'a str],
    main_class: Option<&'a str>,
}

fn run<'a>(build: &'a Build, job: Job, shared: Shared<'_, 'a>) -> Done<'a> {
    let Job {
        node,
        task,
        action,
        previous,
        rerun,
        tests,
    } = job;
    let tasks = build.tasks();
    let run = TaskRun {
        node,
        id: task,
        task: tasks.path(task),
        dir: build.projects().dir(tasks.project(task)),
        spec: tasks.spec(task),
        action,
        build,
        session: shared.session,
        previous,
        tests,
        main_class: None,
    };
    let result = main_class(build, task, action)
        .and_then(|main_class| {
            let run = TaskRun {
                main_class: main_class.as_deref(),
                ..run
            };
            check(run, rerun, shared).and_then(|check| match check {
                Check::NoSource => fingerprint::clean(run.dir, previous).map(|cleaned| {
                    let skipped = previous.is_none().then_some(Log::Skipping(run.task, Skip::NoSource));
                    if let Some(log) = cleaned.then_some(Log::Cleaned(run.task)).or(skipped) {
                        shared.log(node, log);
                    }
                    Execution {
                        outcome: if cleaned { Outcome::Executed } else { Outcome::NoSource },
                        entry: Entry::Forgotten,
                    }
                }),
                Check::UpToDate => Ok(Execution {
                    outcome: Outcome::UpToDate,
                    entry: Entry::Kept,
                }),
                Check::Stale(snapshot, key) => stale(run, (snapshot, key), rerun || shared.rerun_tasks, shared),
            })
        })
        .map_err(|cause| TaskFailure {
            task: tasks.path(task),
            cause,
        });
    Done { node, result }
}

pub fn work<'a>(build: &'a Build, queue: &Receiver<Job<'_>>, shared: Shared<'_, 'a>) {
    queue
        .iter()
        .try_for_each(|job| {
            let done = panic::catch_unwind(AssertUnwindSafe(|| run(build, job, shared)));
            let done = done.unwrap_or_else(|_| panicked(build, job));
            shared.messages.send(Message::Done(done)).map_err(drop)
        })
        .unwrap_or_default();
}

fn main_class<'a>(build: &'a Build, task: TaskId, action: &'a Action) -> Result<Option<Cow<'a, str>>, ActionError> {
    match action {
        Action::JavaExec(launch, _) | Action::CreateStartScripts(StartScripts { launch, .. }) => build
            .main_class(&launch.main_class, build.tasks().project(task))
            .map_err(ActionError::MainClass),
        _ => Ok(None),
    }
}

fn panicked<'a>(build: &'a Build, job: Job) -> Done<'a> {
    Done {
        node: job.node,
        result: Err(TaskFailure {
            task: build.tasks().path(job.task),
            cause: ActionError::Panic,
        }),
    }
}

fn check(run: TaskRun, rerun: bool, shared: Shared<'_, '_>) -> Result<Check, ActionError> {
    let TaskRun {
        node,
        id,
        task,
        dir,
        spec,
        action,
        build,
        session,
        previous,
        tests,
        main_class,
        ..
    } = run;
    if let Some(reads) = shared.reads {
        reads.lock().start(id);
    }
    if spec.sources().next().is_some()
        && fingerprint::is_empty(fingerprint::roots((build, session), dir, spec.sources())?)?
    {
        return Ok(Check::NoSource);
    }
    let (snapshot, inputs) = fingerprint::inputs((build, session), (dir, main_class), (spec, action, tests), shared)?;
    let key = cache::key(inputs);
    let outputs = spec.outputs().next().is_some();
    let disabled = (!spec.cacheable()).then_some(action.caching_disabled());
    let caching = console::caching(task, shared.cache.is_some(), disabled, outputs);
    shared.log(node, caching.unwrap_or(Log::CacheKey(task, key)));
    let up_to_date_when = rerun || !action.can_be_up_to_date();
    let reason = (!outputs && !up_to_date_when)
        .then_some(Change::NoOutputs)
        .or_else(|| shared.rerun_tasks.then_some(Change::RerunTasks))
        .or_else(|| up_to_date_when.then_some(Change::UpToDateWhen))
        .or_else(|| previous.is_none().then_some(Change::NoHistory));
    let previous = previous.filter(|_| reason.is_none());
    let current = previous
        .map(|_| fingerprint::outputs(dir, spec, shared.files))
        .transpose()?
        .unwrap_or_default();
    let changed = previous.map_or_else(
        || reason.map(Changes::from),
        |previous| snapshot.changes(task, previous, &current),
    );
    let Some(changes) = changed else {
        shared.log(node, Log::Skipping(task, Skip::UpToDate));
        return Ok(Check::UpToDate);
    };
    shared.log(node, console::stale(task, &changes));
    Ok(Check::Stale(snapshot, key))
}

fn stale(
    run: TaskRun,
    (snapshot, key): (Snapshot, Hash),
    rerun: bool,
    shared: Shared<'_, '_>,
) -> Result<Execution, ActionError> {
    let TaskRun {
        node, task, dir, spec, ..
    } = run;
    let cache = shared
        .cache
        .filter(|_| spec.cacheable() && spec.outputs().next().is_some());
    if let Some(cache) = cache
        && !rerun
        && cache::load(cache, key, shared.state, dir, spec.outputs(), task)?
    {
        shared.log(node, Log::Loaded(task, key));
        return fingerprint::record((dir, spec), snapshot, Outcome::FromCache, shared);
    }
    let outcome = if act(run, (&snapshot, rerun), shared)? {
        Outcome::Executed
    } else {
        Outcome::UpToDate
    };
    let execution = fingerprint::record((dir, spec), snapshot, outcome, shared)?;
    if let (Some(cache), Entry::Stored(record)) = (cache, &execution.entry) {
        cache::store(cache, key, dir, record, task)?;
        shared.log(node, Log::Stored(task, key));
    }
    Ok(execution)
}

fn act(run: TaskRun, (snapshot, rerun): (&Snapshot, bool), shared: Shared<'_, '_>) -> Result<bool, ActionError> {
    let TaskRun {
        id,
        dir,
        spec,
        build,
        session,
        main_class,
        ..
    } = run;
    Ok(match run.action {
        Action::Exec(command) => job::spawn(
            (Process::from(command), command),
            dir,
            (spec.timeout(), run.node, LogLevel::Quiet),
            shared,
            |code| {
                ActionError::Exit(Exited {
                    program: command.to_string(),
                    code,
                })
            },
        )?,
        Action::Delete(paths) => operations::delete(dir, paths)?,
        Action::Clean(target) => operations::delete(dir, build.tasks().spec(*target).outputs())?,
        Action::Copy(copied) => operations::copy((build, session), dir, copied)?,
        Action::Publishing(action) => raddle_publish::run(build, (dir, run.task), action).map(|()| true)?,
        Action::JavaCompile(java) => compile::run(
            ((build, session), (dir, id, spec)),
            (run.previous, snapshot, rerun),
            (java, run.action),
            (run.node, shared),
        )?,
        Action::Javadoc(javadoc) => {
            let (process, executable, options) = javadoc::command((build, session), dir, id, javadoc)?;
            let program = executable.display();
            job::spawn(
                (process, &program),
                dir,
                (spec.timeout(), run.node, LogLevel::Quiet),
                shared,
                |code| ActionError::Javadoc {
                    options,
                    exit: Exited {
                        program: program.to_string(),
                        code,
                    },
                },
            )?
        }
        Action::JavaExec(java, args) => {
            let (process, executable) = launch::command((build, session), dir, (id, java, main_class), args)?;
            let program = executable.display();
            job::spawn(
                (process, &program),
                dir,
                (spec.timeout(), run.node, LogLevel::Quiet),
                shared,
                |code| {
                    ActionError::Exit(Exited {
                        program: program.to_string(),
                        code,
                    })
                },
            )?
        }
        Action::CreateStartScripts(start) => scripts::write((build, session), (dir, main_class, run.previous), start)?,
        Action::PluginDevelopment(work) => development::run((build, session), dir, work)?,
        Action::Test(suite) => test::run(
            (build, session),
            (dir, id, run.task.name().unwrap_or_default()),
            (suite, run.tests),
            (spec.timeout(), run.node),
            shared,
        )?,
    })
}

pub fn builtin(build: &Build, project: ProjectId, invocation: &Invocation<'_>) -> Result<Option<String>, ActionError> {
    match invocation {
        Invocation::Wrapper(wrapper) => wrapper
            .generate(build.projects().dir(project), build.properties().network().offline)
            .map(|()| None)
            .map_err(ActionError::from),
        _ => raddle_help::run(build, project, invocation)
            .map(Some)
            .map_err(ActionError::Report),
    }
}
