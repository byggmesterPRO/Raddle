use std::{
    borrow::Cow,
    env,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use clap::{Args, CommandFactory, Parser, error::ErrorKind};
use miette::{IntoDiagnostic, Result};
use raddle_configuration_cache::{CacheAction, Request};
use raddle_console::Output;
use raddle_exec::Summary;
use raddle_model::{Build, Builtin, LoadErrorKind, ProjectId, StartParameter};

use super::{
    config::{BUILD_CACHE, END_OF_OPTIONS, NO_COLOR},
    lifecycle,
    logging::Logging,
    options::{ConfigurationCache, Execution, configuration_cache, options},
    report,
    split::split,
    start::Start,
};

#[derive(Debug, Parser)]
#[command(name = "raddle", version, about = "A Rust port of the Gradle build tool.")]
pub struct Cli {
    #[command(flatten)]
    launch: Launch,
    #[command(flatten)]
    start: Start,
}

#[derive(Debug, Args)]
struct Launch {
    #[arg(value_name = "TASK", help = "Tasks to run.")]
    tasks: Vec<String>,
    #[arg(
        short = 'x',
        long = "exclude-task",
        value_name = "TASK",
        help = "Specify a task to be excluded from execution."
    )]
    excluded: Vec<String>,
    #[arg(short = 'm', long, help = "Run the builds with all task actions disabled.")]
    dry_run: bool,
    #[arg(
        short = 'p',
        long,
        value_name = "DIR",
        help = "Specifies the start directory for Raddle. Defaults to current directory."
    )]
    project_dir: Option<PathBuf>,
    #[command(flatten)]
    logging: Logging,
    #[command(flatten)]
    execution: Execution,
    #[command(flatten)]
    configuration: ConfigurationCache,
}

impl Cli {
    pub fn from_env() -> Self {
        let mut command = Self::command();
        command.build();
        let (globals, tasks) = split(
            &command,
            env::args_os().map(|argument| argument.to_string_lossy().into_owned()),
        )
        .unwrap_or_else(|error| command.error(ErrorKind::UnknownArgument, error).exit());
        Self::parse_from(globals.into_iter().chain([END_OF_OPTIONS.to_owned()]).chain(tasks))
    }

    pub fn execute(self, started: Instant) -> ExitCode {
        let Self { launch, start } = self;
        launch.execute(start, started)
    }
}

impl Launch {
    fn execute(&self, start: Start, started: Instant) -> ExitCode {
        let elapsed = || started.elapsed();
        let (mut stdout, mut stderr) = (io::stdout(), io::stderr());
        let terminals = (stdout.is_terminal(), stderr.is_terminal());
        let colors = env::var_os(NO_COLOR).is_none_or(|value| value.is_empty());
        let mut output = Output::new(self.logging.initial(), (&mut stdout, &mut stderr), terminals, colors);
        let user_home = start.user_home();
        match self.load(start.into_parameter(user_home.as_deref()), &mut output) {
            Ok(Some((build, current))) => {
                let mut cached = None;
                let summary = self
                    .logging
                    .configured(build.properties())
                    .and_then(|(level, console)| {
                        output.configure(level, console);
                        self.run(&build, current, user_home.as_deref(), &mut output, &mut cached)
                    });
                report::finish(summary.map(Some), cached, &mut output, elapsed())
            }
            other => report::finish(other.map(|_| None), None, &mut output, elapsed()),
        }
    }

    fn load(&self, parameter: StartParameter, output: &mut Output<'_>) -> Result<Option<(Build, ProjectId)>> {
        let start = match &self.project_dir {
            Some(dir) => Cow::Borrowed(dir.as_path()),
            None => Cow::Owned(env::current_dir().into_diagnostic()?),
        };
        match raddle_model::load(&start, parameter) {
            Err(error) if matches!(error.kind(), LoadErrorKind::NoBuild { .. }) && self.asks_for_help() => {
                report::missing_build(&start, output).map(|()| None).into_diagnostic()
            }
            loaded => {
                let (build, current) = loaded?;
                raddle_script::apply(&build)?;
                Ok(Some((build, current)))
            }
        }
    }

    fn run<'a>(
        &'a self,
        build: &'a Build,
        current: ProjectId,
        user_home: Option<&Path>,
        output: &mut Output<'_>,
        cached: &mut Option<CacheAction>,
    ) -> Result<Summary<'a>> {
        lifecycle::evaluated(build, output).unwrap_or(());
        let build_cache = user_home.map(|home| home.join(BUILD_CACHE));
        let options = options(&self.execution, build.properties(), build_cache.as_deref())?;
        let request = Request {
            current,
            tasks: &self.tasks,
            excluded: &self.excluded,
        };
        let mut work = Vec::new();
        let probed = configuration_cache(&self.configuration, build.properties())
            .then(|| raddle_configuration_cache::probe(build, request, &mut work, output))
            .transpose()?;
        let plan = match probed {
            Some(probed) => {
                let (plan, action) =
                    probed.plan(build, || raddle_plan::plan(build, current, &self.tasks, &self.excluded))?;
                *cached = Some(action);
                plan
            }
            None => raddle_plan::plan(build, current, &self.tasks, &self.excluded)?,
        };
        lifecycle::prepared(build, &plan, output).unwrap_or(());
        if self.dry_run {
            raddle_exec::dry_run(build, &plan, output).unwrap_or(());
            return Ok(Summary::default());
        }
        Ok(raddle_exec::execute(build, &plan, options, output, &mut |_, _| {})?)
    }

    fn asks_for_help(&self) -> bool {
        self.tasks.is_empty() || self.tasks == [Builtin::Help.name()]
    }
}
