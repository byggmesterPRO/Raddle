use std::{
    error::Error,
    fmt,
    io::{self, Write},
    iter,
    path::Path,
    process::ExitCode,
    time::Duration,
};

use miette::Result;
use raddle_configuration_cache::CacheAction;
use raddle_console::{Event, LogLevel, Output, Sink, Status, Style};
use raddle_exec::{BuildFailure, Summary};
use raddle_model::{Builtin, Path as TaskPath};
use raddle_text::{prefixed, terse};

use super::config::{CAUSE_INDENT, CAUSE_PREFIX, DIVIDER};

pub fn finish(
    outcome: Result<Option<Summary<'_>>>,
    cached: Option<CacheAction>,
    output: &mut Output<'_>,
    elapsed: Duration,
) -> ExitCode {
    let (succeeded, statistics) = match outcome {
        Ok(None) => (true, None),
        Ok(Some(summary)) => {
            let statistics = output
                .shows(LogLevel::Lifecycle)
                .then(|| summary.to_string())
                .filter(|line| !line.is_empty());
            let warned = if output.shows(LogLevel::Warn) {
                write!(output.sink(Event::DEPRECATION), "{}", summary.warnings())
            } else {
                Ok(())
            };
            let failures = summary.into_failures();
            warned
                .and_then(|()| failures_report(&mut output.sink(Event::EXCEPTION), &failures))
                .unwrap_or(());
            (failures.is_empty(), statistics)
        }
        Err(error) => {
            let mut err = output.sink(Event::EXCEPTION);
            failure(&mut err, "Build failed with an exception.")
                .and_then(|()| match error.source_code() {
                    Some(_) => write!(err, "\n* What went wrong:\n{error:?}"),
                    None => details(&mut err, error.as_ref()),
                })
                .unwrap_or(());
            (false, None)
        }
    };
    let (event, style, status) = if succeeded {
        (Event::SUCCESS, Style::SuccessHeader, "SUCCESSFUL")
    } else {
        (Event::FAILURE, Style::FailureHeader, "FAILED")
    };
    let written = if succeeded && !output.shows(LogLevel::Lifecycle) {
        Ok(())
    } else {
        let mut sink = output.sink(event);
        writeln!(
            sink,
            "\n{} in {}",
            sink.paint(style, format_args!("BUILD {status}")),
            terse(elapsed)
        )
    };
    written
        .and_then(|()| statistics.map_or(Ok(()), |line| writeln!(output.sink(Event::STATISTICS), "{line}")))
        .and_then(|()| {
            cached
                .filter(|_| output.shows(LogLevel::Warn))
                .map_or(Ok(()), |action| writeln!(output.sink(Event::CACHE_SUMMARY), "{action}"))
        })
        .unwrap_or(());
    if succeeded {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

pub fn missing_build(dir: &Path, output: &mut Output<'_>) -> io::Result<()> {
    if output.shows(LogLevel::Lifecycle) {
        let help = Builtin::Help.name();
        output.header(
            Event::HEADER,
            format_args!("Task {}{help}", TaskPath::ROOT),
            Status::<&str>::Plain,
            false,
        )?;
    }
    write!(
        output.sink(Event::task(LogLevel::Quiet)),
        "{}",
        raddle_help::missing_build(dir)
    )
}

fn failure(out: &mut Sink<'_>, summary: impl fmt::Display) -> io::Result<()> {
    let label = out.paint(Style::Failure, "FAILURE: ");
    writeln!(out, "\n{label}{}", out.paint(Style::Failure, summary))
}

fn failures_report(out: &mut Sink<'_>, failures: &[BuildFailure]) -> io::Result<()> {
    match failures.len() {
        0 => Ok(()),
        1 => failures.iter().try_for_each(|only| {
            failure(out, "Build failed with an exception.")?;
            details(out, only)
        }),
        count => {
            writeln!(
                out,
                "\n{}",
                out.paint(
                    Style::Failure,
                    format_args!("FAILURE: Build completed with {count} failures.")
                )
            )?;
            failures.iter().enumerate().try_for_each(|(index, each)| {
                let title = out.paint(Style::Failure, "Task failed with an exception.");
                let number = index + 1;
                write!(
                    out,
                    "\n{}{title}\n-----------",
                    out.paint(Style::Failure, format_args!("{number}: "))
                )?;
                details(out, each)?;
                writeln!(out, "{DIVIDER}")
            })
        }
    }
}

fn details(out: &mut Sink<'_>, failure: &dyn Error) -> io::Result<()> {
    writeln!(out, "\n* What went wrong:\n{failure}")?;
    iter::successors(failure.source(), |&cause| cause.source()).try_for_each(|cause| {
        let prefix = out.paint(Style::Info, CAUSE_PREFIX);
        writeln!(out, "{prefix}{}", prefixed(cause, CAUSE_INDENT))
    })
}
