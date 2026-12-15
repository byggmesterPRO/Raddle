use std::{
    fmt, iter,
    path::{MAIN_SEPARATOR, Path as FsPath},
};

use raddle_model::{Build, Path, ProjectId, Projects, SEPARATOR, Scope, TaskId, Tasks};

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
pub struct BasicGradleProject<'b> {
    pub project_identifier: ProjectIdentifier<'b>,
    pub name: &'b str,
    pub build_tree_path: &'b Path,
    pub project_directory: &'b FsPath,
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
    root: ProjectId,
    id: ProjectId,
}

#[derive(Debug, Clone, Copy)]
pub struct GradleBuild<'b> {
    build: &'b Build,
    root: ProjectId,
    included: &'b [ProjectId],
}

impl<'b> GradleBuild<'b> {
    pub(crate) const fn new(build: &'b Build) -> Self {
        Self {
            build,
            root: Projects::ROOT,
            included: build.included_builds(),
        }
    }

    #[must_use]
    pub fn build_identifier(&self) -> BuildIdentifier<'b> {
        BuildIdentifier {
            root_dir: self.build.projects().dir(self.root),
        }
    }

    #[must_use]
    pub const fn root_project(&self) -> GradleProject<'b> {
        GradleProject {
            build: self.build,
            root: self.root,
            id: self.root,
        }
    }

    pub fn projects(&self) -> impl Iterator<Item = GradleProject<'b>> + use<'b> {
        let Self { build, root, included } = *self;
        let projects = build.projects();
        projects
            .ids()
            .filter(move |&project| {
                if root == Projects::ROOT {
                    !included.iter().any(|&other| within(projects, other, project))
                } else {
                    within(projects, root, project)
                }
            })
            .map(move |id| GradleProject { build, root, id })
    }

    pub fn included_builds(&self) -> impl Iterator<Item = Self> + use<'b> {
        let build = self.build;
        self.included.iter().map(move |&root| Self {
            build,
            root,
            included: &[],
        })
    }
}

impl<'b> GradleProject<'b> {
    #[must_use]
    pub fn project(&self) -> BasicGradleProject<'b> {
        let projects = self.build.projects();
        BasicGradleProject {
            project_identifier: identifier(projects, self.root, self.id),
            name: projects.name(self.id),
            build_tree_path: projects.path(self.id),
            project_directory: projects.dir(self.id),
        }
    }

    #[must_use]
    pub fn description(&self) -> Option<&'b str> {
        self.build
            .properties()
            .get(Scope::Project(self.id), DESCRIPTION_PROPERTY)
    }

    #[must_use]
    pub fn build_directory(&self) -> impl fmt::Display + use<'b> {
        let dir = self.build.projects().dir(self.id);
        fmt::from_fn(move |f| write!(f, "{}{MAIN_SEPARATOR}{BUILD_DIRECTORY}", dir.display()))
    }

    pub fn tasks(&self) -> impl Iterator<Item = GradleTask<'b>> + use<'b> {
        let (tasks, id) = (self.build.tasks(), self.id);
        let project_identifier = identifier(self.build.projects(), self.root, id);
        let owned = move || tasks.ids().filter(move |&task| tasks.project(task) == id);
        let name = move |task| tasks.path(task).name().unwrap_or_default();
        iter::successors(owned().min_by_key(|&task| name(task)), move |&previous| {
            owned()
                .filter(|&task| name(task) > name(previous))
                .min_by_key(|&task| name(task))
        })
        .map(move |task| task_model(tasks, task, project_identifier))
    }

    pub fn children(&self) -> impl Iterator<Item = Self> + use<'b> {
        let Self { build, root, id } = *self;
        build
            .projects()
            .children(id)
            .iter()
            .map(move |&child| Self { build, root, id: child })
    }

    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        let projects = self.build.projects();
        projects
            .ids()
            .find(|&candidate| projects.children(candidate).contains(&self.id))
            .map(|parent| Self { id: parent, ..*self })
    }

    #[must_use]
    pub fn find_by_path(&self, path: &str) -> Option<Self> {
        (self.project().project_identifier.project_path == path)
            .then_some(*self)
            .or_else(|| self.children().find_map(|child| child.find_by_path(path)))
    }
}

fn identifier(projects: &Projects, root: ProjectId, project: ProjectId) -> ProjectIdentifier<'_> {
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

fn within(projects: &Projects, root: ProjectId, project: ProjectId) -> bool {
    projects
        .path(project)
        .as_ref()
        .strip_prefix(projects.path(root).as_ref())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(SEPARATOR))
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
