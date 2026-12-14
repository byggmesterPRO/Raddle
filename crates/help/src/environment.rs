use std::fmt::Write;

use raddle_model::{Build, ProjectId};
use raddle_text::{capitalized, heading};

use super::{
    Problem,
    config::CLASSPATH,
    dependencies::{Legend, complete, section},
};

pub fn report(out: &mut impl Write, build: &Build, project: ProjectId) -> Result<(), Problem> {
    write!(out, "{}", heading(capitalized(build.projects().display(project))))?;
    let mut legend = Legend::default();
    let mut shown = false;
    build.configurations().buildscript(
        project,
        (
            |_| true,
            |classpath| {
                shown = true;
                section(out, build, classpath, &mut legend).map_err(Problem::from)
            },
        ),
    )?;
    if !shown {
        writeln!(out, "{CLASSPATH}\nNo dependencies")?;
    }
    Ok(complete(out, &legend)?)
}
