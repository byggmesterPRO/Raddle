use std::{
    borrow::Cow,
    env,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use clap::{Args, CommandFactory, Parser, error::ErrorKind};
use miette::{IntoDiagnostic, Result};
use raddle_configuration_cache::Request;
use raddle_exec::{LogLevel, Summary};
use raddle_model::{Build, Builtin, LoadErrorKind, ProjectId, StartParameter};

use super::{
    config::{BUILD_CACHE, END_OF_OPTIONS},
    logging::Logging,
    options::{ConfigurationCache, Execution, configuration_cache, options},
    report::{self, Finished},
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
        let user_home = start.user_home();
        let initial = self.logging.command_line().unwrap_or(LogLevel::Lifecycle);
        match self.load(start.into_parameter(user_home.as_deref()), initial) {
            Ok(Some((build, current))) => match self.logging.level(build.properties()) {
                Ok(level) => report::finish(
                    self.run(&build, current, user_home.as_deref(), level).map(Some),
                    level,
                    elapsed(),
                ),
                Err(error) => report::finish(Err(error), initial, elapsed()),
            },
            other => report::finish(other.map(|_| None), initial, elapsed()),
        }
    }

    fn load(&self, parameter: StartParameter, level: LogLevel) -> Result<Option<(Build, ProjectId)>> {
        let start = match &self.project_dir {
            Some(dir) => Cow::Borrowed(dir.as_path()),
            None => Cow::Owned(env::current_dir().into_diagnostic()?),
        };
        match raddle_model::load(&start, parameter) {
            Err(error) if matches!(error.kind(), LoadErrorKind::NoBuild { .. }) && self.asks_for_help() => {
                report::missing_build(&start, level).map(|()| None).into_diagnostic()
            }
            loaded => Ok(Some(loaded?)),
        }
    }

    fn run<'a>(
        &'a self,
        build: &'a Build,
        current: ProjectId,
        user_home: Option<&Path>,
        level: LogLevel,
    ) -> Result<Finished<'a>> {
        let build_cache = user_home.map(|home| home.join(BUILD_CACHE));
        let options = options(&self.execution, build.properties(), build_cache.as_deref(), level)?;
        let (mut stdout, mut sink) = (io::stdout(), io::sink());
        let lifecycle: &mut dyn Write = if level.shows(LogLevel::Lifecycle) {
            &mut stdout
        } else {
            &mut sink
        };
        let request = Request {
            current,
            tasks: &self.tasks,
            excluded: &self.excluded,
        };
        let probed = configuration_cache(&self.configuration, build.properties())
            .then(|| raddle_configuration_cache::probe(build, request, lifecycle))
            .transpose()?;
        let (plan, cached) = match &probed {
            Some(probed) => probed
                .plan(|| raddle_plan::plan(build, current, &self.tasks, &self.excluded))
                .map(|(plan, action)| (plan, Some(action)))?,
            None => (raddle_plan::plan(build, current, &self.tasks, &self.excluded)?, None),
        };
        if self.dry_run {
            raddle_exec::dry_run(build, &plan, level);
            return Ok((Summary::default(), cached));
        }
        Ok((raddle_exec::execute(build, &plan, options)?, cached))
    }

    fn asks_for_help(&self) -> bool {
        self.tasks.is_empty() || self.tasks == [Builtin::Help.name()]
    }
}
