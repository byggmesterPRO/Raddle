use std::{
    fmt::{self, Write},
    path::MAIN_SEPARATOR,
};

use raddle_model::{Build, Builtin, Path, ProjectId, Projects, SEPARATOR, allprojects};
use raddle_text::{capitalized, forest, heading, tree};

use super::config::COMMAND;

pub fn report(out: &mut impl Write, build: &Build, project: ProjectId) -> fmt::Result {
    let projects = build.projects();
    let children = projects.children(project);
    let hierarchy = tree(
        project,
        |id| projects.children(id).iter().copied(),
        |out, id| write!(out, "{}", capitalized(projects.display(id))),
    );
    write!(
        out,
        "\nProjects:\n{}Location: {}\n\nProject hierarchy:\n\n{hierarchy}",
        heading(capitalized(projects.display(project))),
        projects.dir(project).display()
    )?;
    if children.is_empty() {
        out.write_str("No sub-projects\n")?;
    }
    let within = |id| projects.children(id);
    let mut located = allprojects(project, within)
        .filter(|&id| id != project)
        .collect::<Vec<_>>();
    located.sort_by_key(|&id| projects.path(id).as_ref());
    if !located.is_empty() {
        out.write_str("\nProject locations:\n\n")?;
    }
    let builds = build.included_builds();
    let root = builds
        .iter()
        .copied()
        .find(|&included| allprojects(included, within).any(|id| id == project))
        .unwrap_or(Projects::ROOT);
    located.iter().try_for_each(|&id| {
        let relative = projects
            .dir(id)
            .strip_prefix(projects.dir(root))
            .unwrap_or_else(|_| projects.dir(id));
        writeln!(out, "{} - {MAIN_SEPARATOR}{}", projects.display(id), relative.display())
    })?;
    if project == root && !builds.is_empty() {
        let (listed, _) = forest(
            builds.iter().copied(),
            [],
            |_| None::<ProjectId>,
            |_| [].iter().copied(),
            |out, included, _| write!(out, "Included build '{}'", projects.path(included)),
        );
        write!(out, "\nIncluded builds:\n\n{listed}")?;
    }
    let example = children.first().copied().unwrap_or(project);
    let local = if example == root {
        ""
    } else {
        projects.path(example).relative_to(projects.path(root))
    };
    let tasks = Builtin::Tasks.name();
    let separator = if local.is_empty() { "" } else { ":" };
    write!(
        out,
        "\nTo see a list of the tasks of a project, run {COMMAND} <project-path>:{tasks}\n\
         For example, try running {COMMAND} {SEPARATOR}{local}{separator}{tasks}\n",
    )?;
    if project == root {
        return Ok(());
    }
    let all = Builtin::Projects.name();
    writeln!(
        out,
        "\nTo see a list of all the projects in this build, run {COMMAND} {}{all}",
        Path::ROOT
    )
}
