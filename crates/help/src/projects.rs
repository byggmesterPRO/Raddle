use std::{
    fmt::{self, Write},
    path::MAIN_SEPARATOR,
};

use raddle_model::{Build, Builtin, Path, ProjectId, Projects, SEPARATOR, included_builds};
use raddle_text::{capitalized, forest, heading, tree};
use smallvec::SmallVec;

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
    let mut located = Vec::new();
    let mut pending = SmallVec::<[ProjectId; 16]>::from_slice(children);
    while let Some(id) = pending.pop() {
        located.push(id);
        pending.extend_from_slice(projects.children(id));
    }
    located.sort_by_key(|&id| projects.path(id).as_ref());
    if !located.is_empty() {
        out.write_str("\nProject locations:\n\n")?;
    }
    let root = projects.dir(Projects::ROOT);
    located.iter().try_for_each(|&id| {
        let relative = projects.dir(id).strip_prefix(root).unwrap_or_else(|_| projects.dir(id));
        writeln!(out, "{} - {MAIN_SEPARATOR}{}", projects.display(id), relative.display())
    })?;
    let builds = included_builds(projects).collect::<SmallVec<[ProjectId; 8]>>();
    if !builds.is_empty() && (project == Projects::ROOT || builds.contains(&project)) {
        let (listed, _) = forest(
            builds.iter().copied(),
            [],
            |_| None::<ProjectId>,
            |_| [].iter().copied(),
            |out, build, _| write!(out, "Included build '{}'", projects.path(build)),
        );
        write!(out, "\nIncluded builds:\n\n{listed}")?;
    }
    let example = children.first().copied().unwrap_or(project);
    let tasks = Builtin::Tasks.name();
    let separator = if AsRef::<str>::as_ref(projects.path(example)).ends_with(SEPARATOR) {
        ""
    } else {
        ":"
    };
    write!(
        out,
        "\nTo see a list of the tasks of a project, run {COMMAND} <project-path>:{tasks}\n\
         For example, try running {COMMAND} {}{separator}{tasks}\n",
        projects.path(example),
    )?;
    if project == Projects::ROOT {
        return Ok(());
    }
    let all = Builtin::Projects.name();
    writeln!(
        out,
        "\nTo see a list of all the projects in this build, run {COMMAND} {}{all}",
        Path::ROOT
    )
}
