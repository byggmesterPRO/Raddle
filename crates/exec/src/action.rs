use std::{path::Path, process::Command as Process};

use blake3::Hash;
use parking_lot::Mutex;
use raddle_deps::Session;
use raddle_model::{Action, Build, Path as TaskPath, TaskSpec};
use raddle_plan::NodeId;

use super::{
    ActionError, Exited, LogLevel, Outcome, TaskFailure, cache, fingerprint,
    history::{Entry, Files, Record},
    job::{Done, Execution, Job, Shared, spawn},
    jvm::{javac, javadoc, launch, scripts, test},
    operations,
};

enum Check {
    NoSource,
    UpToDate,
    Stale(Hash),
}

struct TaskRun<'a> {
    node: NodeId,
    task: &'a TaskPath,
    dir: &'a Path,
    spec: &'a TaskSpec,
    action: &'a Action,
    build: &'a Build,
    session: &'a Session,
    previous: Option<&'a Record>,
    tests: &'a [&'a str],
}

pub fn run<'a>(build: &'a Build, job: Job, shared: Shared<'_, 'a>) -> Done<'a> {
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
        task: tasks.path(task),
        dir: build.projects().dir(tasks.project(task)),
        spec: tasks.spec(task),
        action,
        build,
        session: shared.session,
        previous,
        tests,
    };
    let result = check(
        &run,
        previous.filter(|_| !rerun && action.can_be_up_to_date()),
        shared.files,
    )
    .and_then(|check| match check {
        Check::NoSource => fingerprint::clean(run.dir, previous).map(|cleaned| Execution {
            outcome: if cleaned { Outcome::Executed } else { Outcome::NoSource },
            entry: Entry::Forgotten,
        }),
        Check::UpToDate => Ok(Execution {
            outcome: Outcome::UpToDate,
            entry: Entry::Kept,
        }),
        Check::Stale(inputs) => stale(&run, inputs, rerun, shared),
    })
    .map_err(|cause| TaskFailure {
        task: tasks.path(task),
        cause,
    });
    Done { node, result }
}

pub fn panicked<'a>(build: &'a Build, job: Job) -> Done<'a> {
    Done {
        node: job.node,
        result: Err(TaskFailure {
            task: build.tasks().path(job.task),
            cause: ActionError::Panic,
        }),
    }
}

fn check(run: &TaskRun, previous: Option<&Record>, files: &Mutex<Files>) -> Result<Check, ActionError> {
    let TaskRun {
        dir,
        spec,
        action,
        build,
        session,
        tests,
        ..
    } = *run;
    if spec.sources().next().is_some()
        && fingerprint::is_empty(fingerprint::roots((build, session), dir, spec.sources())?)?
    {
        return Ok(Check::NoSource);
    }
    let inputs = fingerprint::inputs((build, session), dir, (spec, action, tests), files)?;
    Ok(match previous {
        Some(record)
            if spec.outputs().next().is_some()
                && record.inputs == *inputs.as_bytes()
                && record.outputs == *fingerprint::outputs(dir, spec, files)?.hash.as_bytes() =>
        {
            Check::UpToDate
        }
        _ => Check::Stale(inputs),
    })
}

fn stale(run: &TaskRun, inputs: Hash, rerun: bool, shared: Shared<'_, '_>) -> Result<Execution, ActionError> {
    let TaskRun {
        task,
        dir,
        spec,
        build,
        session,
        ..
    } = *run;
    let cache = shared
        .cache
        .filter(|_| spec.cacheable() && spec.outputs().next().is_some());
    let key = cache::key(inputs);
    if let Some(cache) = cache
        && !rerun
        && cache::load(cache, key, shared.state, dir, spec.outputs(), task)?
    {
        return fingerprint::record((dir, spec), inputs, Outcome::FromCache, shared.files);
    }
    let did_work = match run.action {
        Action::Exec(command) => spawn(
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
        Action::Copy { from, into } => operations::copy(dir, fingerprint::roots((build, session), dir, from)?, into)?,
        Action::Zip { from, archive } | Action::Jar { from, archive, .. } => {
            let manifest = matches!(run.action, Action::Jar { .. });
            operations::zip(dir, fingerprint::roots((build, session), dir, from)?, archive, manifest)?
        }
        Action::GenerateMavenPom {
            publication,
            destination,
        } => raddle_publish::generate_pom(build, *publication, &dir.join(destination.as_ref())).map(|()| true)?,
        Action::GenerateModuleMetadata { publication, output } => {
            raddle_publish::generate_module(build, *publication, &dir.join(output.as_ref())).map(|()| true)?
        }
        Action::Publish(publish) => raddle_publish::publish(build, publish).map(|()| true)?,
        Action::JavaCompile(compile) => {
            fingerprint::clean(dir, run.previous)?;
            let (process, javac) = javac::command((build, session), dir, task.name().unwrap_or_default(), compile)?;
            spawn(
                (process, &javac.display()),
                dir,
                (spec.timeout(), run.node, LogLevel::Quiet),
                shared,
                |code| ActionError::Compilation { code },
            )?
        }
        Action::Javadoc(javadoc) => {
            let (process, executable, options) =
                javadoc::command((build, session), dir, task.name().unwrap_or_default(), javadoc)?;
            let program = executable.display();
            spawn((process, &program), dir, (spec.timeout(), run.node, LogLevel::Quiet), shared, |code| {
                ActionError::Javadoc {
                    options,
                    exit: Exited {
                        program: program.to_string(),
                        code,
                    },
                }
            })?
        }
        Action::JavaExec(java, args) => {
            let (process, executable) = launch::command((build, session), dir, java, args)?;
            let program = executable.display();
            spawn((process, &program), dir, (spec.timeout(), run.node, LogLevel::Quiet), shared, |code| {
                ActionError::Exit(Exited {
                    program: program.to_string(),
                    code,
                })
            })?
        }
        Action::CreateStartScripts(start) => scripts::write((build, session), (dir, run.previous), start)?,
        Action::Test(suite) => test::run(
            (build, session),
            (dir, task.name().unwrap_or_default()),
            (suite, run.tests),
            (spec.timeout(), run.node),
            shared,
        )?,
    };
    let outcome = if did_work { Outcome::Executed } else { Outcome::UpToDate };
    let execution = fingerprint::record((dir, spec), inputs, outcome, shared.files)?;
    if let (Some(cache), Entry::Stored(record)) = (cache, &execution.entry) {
        cache::store(cache, key, dir, &record.produced, task)?;
    }
    Ok(execution)
}

