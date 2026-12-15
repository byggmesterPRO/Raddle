use std::path::Path as FsPath;

use raddle_model::{Build, Path, ProjectId, Projects, SEPARATOR};

use super::project::{BuildIdentifier, ProjectIdentifier, identifier, parent};

#[derive(Debug, Clone, Copy)]
pub struct BasicGradleProject<'b> {
    projects: &'b Projects,
    root: ProjectId,
    id: ProjectId,
    pub project_identifier: ProjectIdentifier<'b>,
    pub name: &'b str,
    pub build_tree_path: &'b Path,
    pub project_directory: &'b FsPath,
}

impl<'b> BasicGradleProject<'b> {
    fn new(projects: &'b Projects, root: ProjectId, id: ProjectId) -> Self {
        Self {
            projects,
            root,
            id,
            project_identifier: identifier(projects, root, id),
            name: projects.name(id),
            build_tree_path: projects.path(id),
            project_directory: projects.dir(id),
        }
    }

    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        parent(self.projects, self.id).map(|parent| Self::new(self.projects, self.root, parent))
    }

    pub fn children(&self) -> impl Iterator<Item = Self> + use<'b> {
        let (projects, root) = (self.projects, self.root);
        projects
            .children(self.id)
            .iter()
            .map(move |&child| Self::new(projects, root, child))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GradleBuild<'b> {
    included: &'b [ProjectId],
    pub build_identifier: BuildIdentifier<'b>,
    pub root_project: BasicGradleProject<'b>,
}

impl<'b> GradleBuild<'b> {
    pub(crate) fn new(build: &'b Build) -> Self {
        Self::of(build.projects(), Projects::ROOT, build.included_builds())
    }

    fn of(projects: &'b Projects, root: ProjectId, included: &'b [ProjectId]) -> Self {
        let root_project = BasicGradleProject::new(projects, root, root);
        Self {
            included,
            build_identifier: root_project.project_identifier.build_identifier,
            root_project,
        }
    }

    pub fn projects(&self) -> impl Iterator<Item = BasicGradleProject<'b>> + use<'b> {
        let (included, BasicGradleProject { projects, root, .. }) = (self.included, self.root_project);
        projects
            .ids()
            .filter(move |&project| {
                if root == Projects::ROOT {
                    !included.iter().any(|&build| within(projects, build, project))
                } else {
                    within(projects, root, project)
                }
            })
            .map(move |project| BasicGradleProject::new(projects, root, project))
    }

    pub fn included_builds(&self) -> impl Iterator<Item = Self> + use<'b> {
        let projects = self.root_project.projects;
        self.included.iter().map(move |&root| Self::of(projects, root, &[]))
    }
}

fn within(projects: &Projects, root: ProjectId, project: ProjectId) -> bool {
    projects
        .path(project)
        .as_ref()
        .strip_prefix(projects.path(root).as_ref())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(SEPARATOR))
}
