use std::{
    io::{self, Cursor, Write},
    time::SystemTime,
};

use super::{
    LogLevel,
    config::{
        BUILD_LOGGER, CACHE_PROBLEMS, CONFIGURATION_CACHE, CONTINUOUS_BUILD, DEBUG_LABEL, DEPRECATION_HANDLER, DRY_RUN,
        ERROR_LABEL, EXCEPTION_REPORTER, INFO_LABEL, LIFECYCLE_LABEL, PROJECT_EVALUATOR, QUIET_LABEL, RESULT_LOGGER,
        SCRIPT_PROCESSOR, STAMP_CAPACITY, STATISTICS_REPORTER, SYSTEM_ERR, SYSTEM_OUT, TASK, TASK_LOGGER, TEST_COUNT,
        TEST_EVENTS, TIMEOUT_HANDLER, UTC_OFFSET, WARN_LABEL, WORK_PREPARER,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Out,
    Err,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    target: Target,
    level: &'static str,
    category: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Line {
    fresh: bool,
    category: &'static str,
}

impl Event {
    pub const BUILD: Self = Self::new(Target::Out, INFO_LABEL, BUILD_LOGGER);
    pub const EVALUATION: Self = Self::new(Target::Out, INFO_LABEL, SCRIPT_PROCESSOR);
    pub const PREPARATION: Self = Self::new(Target::Out, INFO_LABEL, WORK_PREPARER);
    pub const HEADER: Self = Self::new(Target::Out, LIFECYCLE_LABEL, TASK_LOGGER);
    pub const CONFIGURATION: Self = Self::new(Target::Out, LIFECYCLE_LABEL, PROJECT_EVALUATOR);
    pub const SUCCESS: Self = Self::new(Target::Out, LIFECYCLE_LABEL, RESULT_LOGGER);
    pub const FAILURE: Self = Self::new(Target::Err, ERROR_LABEL, RESULT_LOGGER);
    pub const EXCEPTION: Self = Self::new(Target::Err, ERROR_LABEL, EXCEPTION_REPORTER);
    pub const DEPRECATION: Self = Self::new(Target::Err, WARN_LABEL, DEPRECATION_HANDLER);
    pub const STATISTICS: Self = Self::new(Target::Out, LIFECYCLE_LABEL, STATISTICS_REPORTER);
    pub const CACHE: Self = Self::new(Target::Out, LIFECYCLE_LABEL, CONFIGURATION_CACHE);
    pub const CACHE_SUMMARY: Self = Self::new(Target::Out, WARN_LABEL, CACHE_PROBLEMS);
    pub const CONTINUOUS: Self = Self::new(Target::Out, QUIET_LABEL, CONTINUOUS_BUILD);
    pub const DRY_RUN: Self = Self::new(Target::Out, QUIET_LABEL, DRY_RUN);
    pub const STDOUT: Self = Self::new(Target::Out, QUIET_LABEL, SYSTEM_OUT);
    pub const STDERR: Self = Self::new(Target::Err, ERROR_LABEL, SYSTEM_ERR);
    pub const TEST_EVENT: Self = Self::new(Target::Out, LIFECYCLE_LABEL, TEST_EVENTS);
    pub const TEST_COUNT: Self = Self::new(Target::Err, ERROR_LABEL, TEST_COUNT);
    pub const TIMEOUT: Self = Self::new(Target::Out, WARN_LABEL, TIMEOUT_HANDLER);

    const fn new(target: Target, level: &'static str, category: &'static str) -> Self {
        Self {
            target,
            level,
            category,
        }
    }

    #[must_use]
    pub const fn task(level: LogLevel) -> Self {
        let label = match level {
            LogLevel::Debug => DEBUG_LABEL,
            LogLevel::Info => INFO_LABEL,
            LogLevel::Lifecycle => LIFECYCLE_LABEL,
            LogLevel::Warn => WARN_LABEL,
            LogLevel::Quiet => QUIET_LABEL,
        };
        Self::new(Target::Out, label, TASK)
    }

    pub(crate) const fn target(self) -> Target {
        self.target
    }

    pub(crate) fn start(self, line: &mut Line, writer: &mut dyn Write) -> io::Result<()> {
        if !line.fresh && line.category == self.category {
            return Ok(());
        }
        if !line.fresh {
            writer.write_all(b"\n")?;
        }
        let mut stamp = [0; STAMP_CAPACITY];
        let mut cursor = Cursor::new(&mut stamp[..]);
        write!(cursor, "{}", humantime::format_rfc3339_millis(SystemTime::now()))?;
        let end = usize::try_from(cursor.position()).unwrap_or_default().saturating_sub(1);
        writer.write_all(&stamp[..end])?;
        write!(writer, "{UTC_OFFSET} [{}] [{}] ", self.level, self.category)?;
        line.category = self.category;
        Ok(())
    }
}

impl Line {
    pub(crate) const FRESH: Self = Self {
        fresh: true,
        category: "",
    };

    pub(crate) const fn ended(&mut self, ended: bool) {
        self.fresh = ended;
    }
}
