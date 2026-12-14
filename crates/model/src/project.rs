use std::{
    collections::BTreeMap,
    fmt, iter,
    path::{Path as FsPath, PathBuf},
};

use raddle_rows::Rows;
use typed_index_collections::{TiSlice, TiVec};

mod layout;
mod project_property;
mod properties;

pub use project_property::{project_properties, project_property};
pub use properties::{Network, Properties, Property, Scope, StartParameter, Writes};

use super::{
    Build, LoadError, LoadErrorKind, Path, ProjectId, Publications, ReferenceError,
    config::{self, BUILD_SRC, GROUP_SEPARATOR, SEPARATOR},
    name::{Include, NameError},
};

type Included = Vec<(ProjectId, String)>;

#[derive(Debug)]
pub struct Projects {
    root_name: String,
    included: Included,
    path: TiVec<ProjectId, Path>,
    dir: TiVec<ProjectId, PathBuf>,
    parent: TiVec<ProjectId, Option<ProjectId>>,
    children: Rows<ProjectId, ProjectId>,
    default_tasks: Rows<ProjectId, String>,
    rules: Rows<ProjectId, &'static str>,
    status: TiVec<ProjectId, &'static str>,
}

impl Projects {
    pub const ROOT: ProjectId = ProjectId(0);

    pub fn ids(&self) -> impl ExactSizeIterator<Item = ProjectId> {
        self.path.keys()
    }

    #[must_use]
    pub fn path(&self, id: ProjectId) -> &Path {
        &self.path[id]
    }

    #[must_use]
    pub fn name(&self, id: ProjectId) -> &str {
        name(&self.path[id], id, (&self.root_name, &self.included))
    }

    #[must_use]
    pub fn dir(&self, id: ProjectId) -> &FsPath {
        &self.dir[id]
    }

    #[must_use]
    pub fn default_tasks(&self, id: ProjectId) -> &[String] {
        self.default_tasks.get(id)
    }

    pub(crate) fn find(&self, from: ProjectId, path: Path) -> Result<ProjectId, ReferenceError> {
        let root = self.build_root(from);
        let build = &self.path[root];
        let path = if path.is_absolute() {
            identity(build, path)
        } else {
            self.path[from].absolute(path)
        };
        let found = find(&self.path, &path).filter(|&project| self.build_root(project) == root);
        found.ok_or_else(|| {
            let local = Path::parse(&format!("{SEPARATOR}{}", path.relative_to(build)));
            ReferenceError::Project(local.unwrap_or(path), build.to_string())
        })
    }

    #[must_use]
    pub fn rules(&self, id: ProjectId) -> &[&'static str] {
        self.rules.get(id)
    }

    pub(crate) fn status(&self, id: ProjectId) -> &'static str {
        self.status[id]
    }

    pub(crate) fn parent(&self, id: ProjectId) -> Option<ProjectId> {
        self.parent[id]
    }

    pub(crate) fn build_root(&self, id: ProjectId) -> ProjectId {
        iter::successors(Some(id), |&project| self.parent[project])
            .last()
            .unwrap_or(id)
    }

    pub fn included_builds(&self) -> impl Iterator<Item = ProjectId> {
        self.included.iter().map(|&(root, _)| root)
    }

    #[must_use]
    pub fn children(&self, id: ProjectId) -> &[ProjectId] {
        self.children.get(id)
    }

    #[must_use]
    pub fn is_within(&self, id: ProjectId, ancestor: ProjectId) -> bool {
        iter::successors(Some(id), |&project| self.parent[project]).any(|project| project == ancestor)
    }

    #[must_use]
    pub fn display(&self, id: ProjectId) -> impl fmt::Display {
        fmt::from_fn(move |f| match id {
            Self::ROOT => write!(f, "root project '{}'", self.name(id)),
            _ => write!(f, "project '{}'", self.path[id]),
        })
    }
}

type Located = BTreeMap<(usize, Path), PathBuf>;

type Settings = (Path, PathBuf, String, Vec<Include>);

#[derive(Debug)]
pub struct Layout {
    root_name: String,
    included: Included,
    path: TiVec<ProjectId, Path>,
    dir: TiVec<ProjectId, PathBuf>,
}

impl Layout {
    pub(crate) fn new(
        main: (Path, PathBuf, String, Vec<Include>),
        included: Vec<(Path, PathBuf, String, Vec<Include>)>,
    ) -> Result<Self, LoadError> {
        let mut located = Located::new();
        let (_, root_name) = layout::locate(main, &mut located)?;
        let included = included
            .into_iter()
            .map(|settings| layout::locate(settings, &mut located))
            .collect::<Result<Vec<_>, _>>()?;
        let (path, dir): (TiVec<ProjectId, Path>, TiVec<ProjectId, PathBuf>) =
            located.into_iter().map(|((_, path), dir)| (path, dir)).unzip();
        let included = included
            .into_iter()
            .filter_map(|(build, name)| Some((find(&path, &build)?, name)))
            .collect();
        Ok(Self {
            root_name,
            included,
            path,
            dir,
        })
    }

    pub(crate) fn checked(mut self) -> Result<Self, LoadError> {
        if let Some(missing) = self.dir.iter().skip(1).position(|dir| !dir.is_dir()) {
            let missing = ProjectId::from(missing + 1);
            let (path, dir) = (self.path.swap_remove(missing), self.dir.swap_remove(missing));
            return Err(LoadErrorKind::MissingProjectDir { path, dir }.into());
        }
        Ok(self)
    }

    pub(crate) fn dirs(&self) -> &TiSlice<ProjectId, PathBuf> {
        &self.dir
    }

    pub(crate) fn named(&self) -> impl Iterator<Item = (&PathBuf, &str)> {
        self.dir
            .iter_enumerated()
            .map(|(id, dir)| (dir, name(&self.path[id], id, (&self.root_name, &self.included))))
    }

    pub(crate) fn into_root_name(self) -> String {
        self.root_name
    }

    pub(crate) fn into_projects(
        self,
        default_tasks: TiVec<ProjectId, Vec<String>>,
        rules: TiVec<ProjectId, Vec<&'static str>>,
        status: TiVec<ProjectId, &'static str>,
    ) -> Projects {
        let Self {
            root_name,
            included,
            path,
            dir,
        } = self;
        debug_assert!(path.len() == dir.len() && path.len() == default_tasks.len());
        debug_assert_eq!(path.first(), Some(&Path::ROOT));
        let parent: TiVec<ProjectId, Option<ProjectId>> = path
            .iter_enumerated()
            .map(|(id, child)| {
                let root = included.iter().any(|&(root, _)| root == id);
                child.parent().filter(|_| !root).and_then(|parent| find(&path, &parent))
            })
            .collect();
        let children = Rows::grouped(
            path.len(),
            parent
                .iter_enumerated()
                .filter_map(|(child, &parent)| Some((parent?, child))),
        );
        Projects {
            root_name,
            included,
            path,
            dir,
            parent,
            children,
            default_tasks: default_tasks.into_iter().collect(),
            rules: rules.into_iter().collect(),
            status,
        }
    }
}

pub fn composite_providers<'a>(
    (projects, publications): (&'a Projects, &'a Publications),
    group: &'a str,
    name: &'a str,
) -> impl Iterator<Item = ProjectId> + 'a {
    projects.ids().filter(move |&project| {
        let module = publications.implicit(project);
        projects.build_root(project) != Projects::ROOT && module.group == group && module.artifact == name
    })
}

pub(crate) fn implicit_group(projects: &Projects, project: ProjectId) -> impl fmt::Display {
    let root = projects.build_root(project);
    fmt::from_fn(move |f| {
        if project == root {
            return Ok(());
        }
        f.write_str(projects.name(root))?;
        let local = projects.path(project).relative_to(projects.path(root));
        local.rsplit_once(SEPARATOR).map_or(Ok(()), |(parent, _)| {
            parent
                .split(SEPARATOR)
                .try_for_each(|segment| write!(f, "{GROUP_SEPARATOR}{segment}"))
        })
    })
}

fn identity(build: &Path, local: Path) -> Path {
    match (*build == Path::ROOT, local == Path::ROOT) {
        (true, _) => local,
        (false, true) => Path::ROOT.child(build.relative_to(&Path::ROOT)),
        (false, false) => build.child(local.relative_to(&Path::ROOT)),
    }
}

fn name<'a>(path: &'a Path, id: ProjectId, (root_name, included): (&'a str, &'a [(ProjectId, String)])) -> &'a str {
    if id == Projects::ROOT {
        return root_name;
    }
    included
        .iter()
        .find(|(root, _)| *root == id)
        .map_or_else(|| path.name().unwrap_or_default(), |(_, name)| name.as_str())
}

fn find(paths: &TiSlice<ProjectId, Path>, path: &Path) -> Option<ProjectId> {
    paths
        .binary_search_by(|probe| (probe.depth(), probe).cmp(&(path.depth(), path)))
        .ok()
}
