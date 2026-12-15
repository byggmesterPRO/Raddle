use std::{
    convert::Infallible,
    io::{self, IsTerminal, Read, Write},
    ops::ControlFlow,
    process::ExitCode,
    thread,
};

use crossbeam_channel::{Receiver, bounded, never};
use raddle_console::{Event, Output, Style};
use raddle_continuous::{Exit, Waiting};

use super::config::{CANCEL_KEY, EXIT_HINT};

/// Disconnects when the user asks to stop.
pub type Cancelled = Receiver<Infallible>;

/// Waits until a build should run again, or ends with the last build's code.
pub fn next(
    waiting: Result<Waiting<'_>, Exit>,
    code: ExitCode,
    cancelled: &mut Option<Cancelled>,
    output: &mut Output<'_>,
) -> ControlFlow<ExitCode> {
    let mut out = output.sink(Event::CONTINUOUS);
    let waiting = match waiting {
        Ok(waiting) => waiting,
        Err(exit) => {
            writeln!(out, "\n{}", out.paint(Style::Failure, exit)).unwrap_or(());
            return ControlFlow::Break(code);
        }
    };
    let interactive = io::stdin().is_terminal();
    let hint = if interactive { EXIT_HINT } else { "" };
    writeln!(out, "\nWaiting for changes to input files...{hint}").unwrap_or(());
    let cancelled = cancelled.get_or_insert_with(|| if interactive { cancel_key() } else { never() });
    let Some(changes) = waiting.changed(cancelled) else {
        writeln!(out, "Build cancelled.").unwrap_or(());
        return ControlFlow::Break(code);
    };
    writeln!(out, "{changes}Change detected, executing build...\n").unwrap_or(());
    ControlFlow::Continue(())
}

/// Reads the terminal until the cancel key or the end of input, and then hangs up.
fn cancel_key() -> Cancelled {
    let (pressed, cancelled) = bounded(0);
    thread::spawn(move || {
        io::stdin()
            .lock()
            .bytes()
            .map_while(Result::ok)
            .find(|&key| key == CANCEL_KEY);
        drop(pressed);
    });
    cancelled
}
