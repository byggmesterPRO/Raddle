use std::io::{self, Write};

use raddle_console::{ConsoleOutput, LogLevel, Output};
use raddle_model::{Build, ProjectId};

use super::{
    config::{EXCLUDED, OPTIONS},
    error::{BuildError, BuildFailures},
    event::ProgressEvent,
};

pub struct BuildLauncher<'c, 'w> {
    build: &'c Build,
    current: ProjectId,
    tasks: &'w [&'w str],
    standard_output: Option<&'w mut dyn Write>,
    standard_error: Option<&'w mut dyn Write>,
    color_output: bool,
    listener: Option<&'w mut dyn for<'e> FnMut(ProgressEvent<'e>)>,
}

impl<'c, 'w> BuildLauncher<'c, 'w> {
    pub(crate) const fn new(build: &'c Build, current: ProjectId) -> Self {
        Self {
            build,
            current,
            tasks: &[],
            standard_output: None,
            standard_error: None,
            color_output: false,
            listener: None,
        }
    }

    #[must_use]
    pub const fn for_tasks(mut self, tasks: &'w [&'w str]) -> Self {
        self.tasks = tasks;
        self
    }

    #[must_use]
    pub const fn set_standard_output(mut self, output: &'w mut dyn Write) -> Self {
        self.standard_output = Some(output);
        self
    }

    #[must_use]
    pub const fn set_standard_error(mut self, error: &'w mut dyn Write) -> Self {
        self.standard_error = Some(error);
        self
    }

    #[must_use]
    pub const fn set_color_output(mut self, color_output: bool) -> Self {
        self.color_output = color_output;
        self
    }

    #[must_use]
    pub const fn add_progress_listener(mut self, listener: &'w mut dyn for<'e> FnMut(ProgressEvent<'e>)) -> Self {
        self.listener = Some(listener);
        self
    }

    pub fn run(self) -> Result<(), BuildError<'c>> {
        let Self {
            build,
            current,
            tasks,
            standard_output,
            standard_error,
            color_output,
            mut listener,
        } = self;
        let (mut out, mut err) = (io::sink(), io::sink());
        let console = if color_output {
            ConsoleOutput::Colored
        } else {
            ConsoleOutput::Plain
        };
        let streams: (&mut dyn Write, &mut dyn Write) =
            (standard_output.unwrap_or(&mut out), standard_error.unwrap_or(&mut err));
        let mut output = Output::new((LogLevel::Lifecycle, console), streams, (false, false), color_output);
        let plan = raddle_plan::plan(build, current, tasks, EXCLUDED)?;
        let failures = raddle_exec::execute(build, &plan, OPTIONS, &mut output, &mut |task, outcome| {
            if let Some(listener) = listener.as_deref_mut() {
                listener(ProgressEvent::from((task, outcome)));
            }
        })?
        .into_failures();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(BuildError::Failed {
                cause: BuildFailures(failures.len()),
                failures,
            })
        }
    }
}
