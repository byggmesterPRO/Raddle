mod args;
mod config;
mod continuous;
mod lifecycle;
mod logging;
mod options;
mod report;
mod split;
mod start;

use std::{ops::ControlFlow, process::ExitCode, time::Instant};

use args::Cli;

fn main() -> ExitCode {
    let mut cancelled = None;
    loop {
        let started = Instant::now();
        if let ControlFlow::Break(code) = Cli::from_env().execute(started, &mut cancelled) {
            return code;
        }
    }
}
