use std::{fmt, path::Path, thread};

use crossbeam_channel::{RecvTimeoutError, Sender};
use fixedbitset::FixedBitSet;
use parking_lot::Mutex;
use raddle_console::{LogLevel, Output};
use raddle_deps::Session;
use raddle_java_compiler::Compilers;
use raddle_model::{Action, Build, TaskId, Work};
use raddle_plan::{ExecutionPlan, NodeId, Progress};
use raddle_text::terse;
use smallvec::SmallVec;
use typed_index_collections::TiVec;

use super::{
    Listener, Options, Outcome, Reads, Summary, action,
    config::{RECYCLED, TICK},
    console::{self, Console},
    error::{Invalid, Predicate, Stalled, TaskFailure},
    history::{Entry, Files, Tasks},
    job::{Chunk, Done, Job, Message, Shared},
    readiness::Readiness,
};

pub type Records = TiVec<NodeId, Entry>;

pub fn run<'a>(
    build: &'a Build,
    plan: &ExecutionPlan,
    options: Options<'_>,
    history: &Tasks,
    (files, session, reads): (&Mutex<Files>, &Session, Option<&Mutex<Reads>>),
    state: &Path,
    (output, listener): (&mut Output<'_>, Listener<'_>),
) -> (Summary<'a>, Records) {
    let (jobs, queue) = crossbeam_channel::unbounded::<Job>();
    let (messages, inbox) = crossbeam_channel::unbounded::<Message<'a>>();
    let (recycle, recycled) = crossbeam_channel::bounded::<Vec<u8>>(RECYCLED);
    let level = console::level(output);
    let info = level <= LogLevel::Info;
    let console = Console::new(
        (output, listener),
        (plan.nodes().count(), plan.tasks().len(), options.workers.get()),
        recycle,
    );
    let mut scheduler = Scheduler::new(build, plan, (options, info), history, console);
    let compilers = Compilers::new(build.properties().gradle_user_home().unwrap_or(state), options.daemon);
    thread::scope(|scope| {
        let shared = Shared {
            messages: &messages,
            recycled: &recycled,
            files,
            reads,
            session,
            cache: options.build_cache,
            state,
            compilers: &compilers,
            rerun_tasks: options.rerun,
            level,
        };
        let queue = &queue;
        (0..options.workers.get()).for_each(|_| drop(scope.spawn(move || action::work(build, queue, shared))));
        while scheduler.dispatch(&jobs) {
            match inbox.recv_timeout(TICK) {
                Ok(Message::Output(chunk)) => scheduler.output(chunk),
                Ok(Message::Log(chunk)) => scheduler.log(chunk),
                Ok(Message::Timeout(node)) => scheduler.timeout(node),
                Ok(Message::Done(done)) => scheduler.finish(done),
                Err(RecvTimeoutError::Timeout) => scheduler.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        drop(jobs);
    });
    scheduler.into_results()
}

struct Scheduler<'a, 'p, 'w> {
    build: &'a Build,
    plan: &'p ExecutionPlan<'p>,
    options: Options<'p>,
    info: bool,
    history: &'p Tasks<'p>,
    readiness: Readiness,
    records: Records,
    busy: FixedBitSet,
    running: usize,
    aborted: bool,
    summary: Summary<'a>,
    console: Console<'p, 'w>,
}

impl<'a: 'p, 'p, 'w> Scheduler<'a, 'p, 'w> {
    fn new(
        build: &'a Build,
        plan: &'p ExecutionPlan<'p>,
        (options, info): (Options<'p>, bool),
        history: &'p Tasks<'p>,
        console: Console<'p, 'w>,
    ) -> Self {
        Self {
            build,
            plan,
            options,
            info,
            history,
            readiness: Readiness::new(plan),
            records: plan.nodes().map(|_| Entry::Kept).collect(),
            busy: FixedBitSet::with_capacity(build.projects().ids().len()),
            running: 0,
            aborted: false,
            summary: Summary::default(),
            console,
        }
    }

    fn dispatch(&mut self, jobs: &Sender<Job<'p>>) -> bool {
        let mut deferred = SmallVec::<[NodeId; 8]>::new();
        while self.running < self.options.workers.get()
            && let Some(node) = self.readiness.pop()
        {
            let Some(task) = self.plan.task(node) else {
                self.readiness.settle(self.plan, node, Progress::Skipped);
                continue;
            };
            if self.busy.contains(self.build.tasks().project(task).into()) {
                deferred.push(node);
            } else if self
                .plan
                .is_blocked(node, |other| self.readiness.progress(other), self.aborted)
            {
                self.readiness.settle(self.plan, node, Progress::Blocked);
            } else {
                self.start(node, jobs);
            }
        }
        self.readiness.defer(deferred);
        self.running > 0
    }

    fn start(&mut self, node: NodeId, jobs: &Sender<Job<'p>>) {
        self.readiness.start(self.plan, node);
        let task = self.plan.tasks()[node];
        let tasks = self.build.tasks();
        self.console.start(tasks.path(task));
        let project = tasks.project(task);
        let unsatisfied =
            tasks
                .spec(task)
                .unsatisfied(self.build.properties(), project, self.build.projects().dir(project));
        let outcome = match unsatisfied {
            Ok(None) => return self.execute(node, task, jobs),
            Ok(Some(reason)) => {
                self.console.skip(node, tasks.path(task), reason);
                Outcome::Skipped
            }
            Err(source) => {
                self.summary.fail(Predicate {
                    task: tasks.path(task),
                    source,
                });
                self.aborted = !self.options.keep_going;
                self.console
                    .finish(node, tasks.path(task), Outcome::Failed, None::<&str>);
                Outcome::Failed
            }
        };
        self.readiness.settle(self.plan, node, outcome.into());
    }

    fn execute(&mut self, node: NodeId, task: TaskId, jobs: &Sender<Job<'p>>) {
        let tasks = self.build.tasks();
        let work = tasks.spec(task).work();
        let outcome = match work {
            Work::Action(action) => return self.submit(node, action, jobs),
            Work::Invalid(problem) => {
                self.summary.fail(Invalid {
                    task: tasks.path(task),
                    problem,
                });
                self.aborted = !self.options.keep_going;
                Outcome::Failed
            }
            Work::Lifecycle
                if self
                    .plan
                    .dependencies_skipped(node, |other| self.readiness.progress(other)) =>
            {
                Outcome::UpToDate
            }
            Work::Lifecycle | Work::Builtin(_) => Outcome::Executed,
        };
        let report = match self
            .plan
            .invocation(node)
            .map(|invocation| action::builtin(self.build, tasks.project(task), invocation))
        {
            Some(Err(cause)) => {
                self.summary.fail(TaskFailure {
                    task: tasks.path(task),
                    cause,
                });
                self.aborted = !self.options.keep_going;
                self.summary.count(Outcome::Failed);
                self.console
                    .finish(node, tasks.path(task), Outcome::Failed, None::<&str>);
                self.readiness.settle(self.plan, node, Outcome::Failed.into());
                return;
            }
            Some(Ok(report)) => report,
            None => None,
        };
        if matches!(work, Work::Builtin(_)) {
            self.summary.count(outcome);
        }
        let (path, report) = (tasks.path(task), report.as_deref());
        let logged = console::untracked(path, work, self.options.build_cache.is_some()).filter(|_| self.info);
        let content = (logged.is_some() || report.is_some()).then_some(fmt::from_fn(|f| {
            logged.as_ref().map_or(Ok(()), |logged| write!(f, "{logged}"))?;
            report.map_or(Ok(()), |report| f.write_str(report))
        }));
        self.console.finish(node, path, outcome, content);
        self.readiness.settle(self.plan, node, outcome.into());
    }

    fn submit(&mut self, node: NodeId, action: &'p Action, jobs: &Sender<Job<'p>>) {
        let (task, tasks) = (self.plan.tasks()[node], self.build.tasks());
        let job = Job {
            node,
            task,
            action,
            previous: self.history.get(tasks.path(task).as_ref()),
            rerun: self.plan.reruns(node),
            tests: self.plan.tests(node),
        };
        if jobs.send(job).is_ok() {
            self.running += 1;
            self.busy.insert(tasks.project(task).into());
        } else {
            self.console
                .finish(node, tasks.path(task), Outcome::Failed, None::<&str>);
            self.readiness.settle(self.plan, node, Progress::Blocked);
        }
    }

    fn log(&mut self, chunk: Chunk) {
        self.console.log(chunk);
    }

    fn output(&mut self, chunk: Chunk) {
        let task = self.build.tasks().path(self.plan.tasks()[chunk.node]);
        self.console.output(chunk, task, self.running == 1);
    }

    fn timeout(&mut self, node: NodeId) {
        let tasks = self.build.tasks();
        let task = self.plan.tasks()[node];
        if let Some(timeout) = tasks.spec(task).timeout() {
            self.console.warn(format_args!(
                "Requesting stop of task '{}' as it has exceeded its configured timeout of {}.",
                tasks.path(task),
                terse(timeout)
            ));
        }
    }

    fn finish(&mut self, done: Done<'a>) {
        let task = self.plan.tasks()[done.node];
        self.running -= 1;
        self.busy.remove(self.build.tasks().project(task).into());
        let outcome = match done.result {
            Ok(execution) => {
                self.records[done.node] = execution.entry;
                self.summary.count(execution.outcome);
                execution.outcome
            }
            Err(failure) => {
                self.records[done.node] = Entry::Failed;
                self.summary.fail(failure);
                self.aborted = !self.options.keep_going;
                Outcome::Failed
            }
        };
        self.console
            .finish(done.node, self.build.tasks().path(task), outcome, None::<&str>);
        self.readiness.settle(self.plan, done.node, outcome.into());
    }

    fn tick(&mut self) {
        self.console.redraw();
    }

    fn into_results(mut self) -> (Summary<'a>, Records) {
        self.console.clear();
        if self.readiness.is_stalled() {
            self.summary.fail(Stalled);
        }
        (self.summary, self.records)
    }
}
