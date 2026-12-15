use std::{
    fmt,
    path::{MAIN_SEPARATOR, Path as FsPath},
};

use raddle_model::{Build, Path, ProjectId, Projects, Scope, TaskId, Tasks};

use super::config::{BUILD_DIRECTORY, DESCRIPTION_PROPERTY, ROOT_PATH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildIdentifier<'b> {
    pub root_dir: &'b FsPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectIdentifier<'b> {
    pub build_identifier: BuildIdentifier<'b>,
    pub project_path: &'b str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradleTask<'b> {
    pub project_identifier: ProjectIdentifier<'b>,
    pub path: &'b Path,
    pub name: &'b str,
    pub description: Option<&'b str>,
    pub group: Option<&'b str>,
    pub public: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct GradleProject<'b> {
    build: &'b Build,
    id: ProjectId,
    pub project_identifier: ProjectIdentifier<'b>,
    pub name: &'b str,
    pub description: Option<&'b str>,
    pub build_tree_path: &'b Path,
    pub project_directory: &'b FsPath,
}

impl<'b> GradleProject<'b> {
    pub(crate) fn new(build: &'b Build, id: ProjectId) -> Self {
        let projects = build.projects();
        Self {
            build,
            id,
            project_identifier: identifier(projects, Projects::ROOT, id),
            name: projects.name(id),
            description: build.properties().get(Scope::Project(id), DESCRIPTION_PROPERTY),
            build_tree_path: projects.path(id),
            project_directory: projects.dir(id),
        }
    }

    #[must_use]
    pub fn build_directory(&self) -> impl fmt::Display + use<'b> {
        let dir = self.project_directory;
        fmt::from_fn(move |f| write!(f, "{}{MAIN_SEPARATOR}{BUILD_DIRECTORY}", dir.display()))
    }

    pub fn tasks(&self) -> impl Iterator<Item = GradleTask<'b>> + use<'b> {
        let (tasks, id, project_identifier) = (self.build.tasks(), self.id, self.project_identifier);
        tasks
            .ids()
            .filter(move |&task| tasks.project(task) == id)
            .map(move |task| task_model(tasks, task, project_identifier))
    }

    pub fn children(&self) -> impl Iterator<Item = Self> + use<'b> {
        let build = self.build;
        build
            .projects()
            .children(self.id)
            .iter()
            .map(move |&child| Self::new(build, child))
    }

    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        parent(self.build.projects(), self.id).map(|parent| Self::new(self.build, parent))
    }

    #[must_use]
    pub fn find_by_path(&self, path: &str) -> Option<Self> {
        (self.project_identifier.project_path == path)
            .then_some(*self)
            .or_else(|| self.children().find_map(|child| child.find_by_path(path)))
    }
}

pub(crate) fn identifier(projects: &Projects, root: ProjectId, project: ProjectId) -> ProjectIdentifier<'_> {
    let path = projects.path(project).as_ref();
    let project_path = if root == Projects::ROOT {
        path
    } else {
        path.strip_prefix(projects.path(root).as_ref())
            .filter(|local| !local.is_empty())
            .unwrap_or(ROOT_PATH)
    };
    ProjectIdentifier {
        build_identifier: BuildIdentifier {
            root_dir: projects.dir(root),
        },
        project_path,
    }
}

pub(crate) fn parent(projects: &Projects, project: ProjectId) -> Option<ProjectId> {
    projects
        .ids()
        .find(|&candidate| projects.children(candidate).contains(&project))
}

fn task_model<'b>(tasks: &'b Tasks, task: TaskId, project_identifier: ProjectIdentifier<'b>) -> GradleTask<'b> {
    let (path, spec) = (tasks.path(task), tasks.spec(task));
    GradleTask {
        project_identifier,
        path,
        name: path.name().unwrap_or_default(),
        description: spec.description(),
        group: spec.group(),
        public: spec.group().is_some_and(|group| !group.is_empty()),
    }
}
