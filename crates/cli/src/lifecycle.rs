use std::{
    fmt,
    io::{self, Write},
    path::MAIN_SEPARATOR,
};

use itertools::Itertools;
use raddle_console::{Event, LogLevel, Output, Status};
use raddle_model::{BUILD_FILE, Build, ProjectId, Projects, SETTINGS_FILE, TaskId};
use raddle_plan::ExecutionPlan;

pub fn evaluated(build: &Build, output: &mut Output<'_>) -> io::Result<()> {
    if !output.shows(LogLevel::Info) {
        return Ok(());
    }
    let projects = build.projects();
    let file = move |project: ProjectId, name: &'static str| {
        fmt::from_fn(move |f| write!(f, "{}{MAIN_SEPARATOR}{name}", projects.dir(project).display()))
    };
    let mut out = output.sink(Event::BUILD);
    writeln!(out, "Starting Build")?;
    writeln!(
        out,
        "Settings evaluated using settings file '{}'.",
        file(Projects::ROOT, SETTINGS_FILE)
    )?;
    writeln!(
        out,
        "Projects loaded. Root project using build file '{}'.",
        file(Projects::ROOT, BUILD_FILE)
    )?;
    let included = projects.ids().map(|project| projects.display(project)).format(", ");
    writeln!(out, "Included projects: [{included}]")?;
    projects.ids().try_for_each(|project| {
        let path = projects.path(project);
        output.header(
            Event::CONFIGURATION,
            format_args!("Configure project {path}"),
            Status::<&str>::Plain,
            true,
        )?;
        let (display, script) = (projects.display(project), file(project, BUILD_FILE));
        writeln!(
            output.sink(Event::EVALUATION),
            "Evaluating {display} using build file '{script}'."
        )
    })?;
    writeln!(output.sink(Event::BUILD), "All projects evaluated.")
}

pub fn prepared(build: &Build, plan: &ExecutionPlan<'_>, output: &mut Output<'_>) -> io::Result<()> {
    if !output.shows(LogLevel::Info) {
        return Ok(());
    }
    let mut out = output.sink(Event::PREPARATION);
    writeln!(
        out,
        "Tasks to be executed: [{}]",
        listed(build, plan.tasks().iter().copied())
    )?;
    writeln!(out, "Tasks that were excluded: [{}]", listed(build, plan.excluded()))
}

fn listed(build: &Build, tasks: impl Iterator<Item = TaskId>) -> impl fmt::Display {
    tasks
        .map(move |task| fmt::from_fn(move |f| write!(f, "task '{}'", build.tasks().path(task))))
        .format(", ")
}
