use std::{
    collections::{BTreeMap, btree_map::Entry},
    fmt, iter,
    path::{Path as FsPath, PathBuf},
};

use raddle_rows::Rows;
use typed_index_collections::{TiSlice, TiVec};

mod project_property;
mod properties;

pub use project_property::{project_properties, project_property};
pub use properties::{Network, Properties, Property, Scope, StartParameter, Writes};

use super::{
    Build, LoadError, LoadErrorKind, Path, ProjectId, ReferenceError,
    config::{self, BUILD_SRC, GROUP_SEPARATOR, SEPARATOR},
    name::IncludedBuildError,
};

#[derive(Debug)]
pub struct Projects {
    builds: Vec<(ProjectId, String)>,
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
        name(&self.path[id], id, &self.builds)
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
            identity(build, &path)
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

pub type Definition = (Path, PathBuf, String, Vec<Path>);

#[derive(Debug)]
pub struct Layout {
    builds: Vec<(ProjectId, String)>,
    path: TiVec<ProjectId, Path>,
    dir: TiVec<ProjectId, PathBuf>,
}

impl Layout {
    pub(crate) fn new(definitions: Vec<Definition>) -> Result<Self, LoadError> {
        let mut located = BTreeMap::new();
        let mut roots = Vec::with_capacity(definitions.len());
        for (build, root, name, include) in definitions {
            let local = include
                .into_iter()
                .flat_map(|path| iter::successors(Some(path), Path::parent));
            for path in iter::once(Path::ROOT).chain(local) {
                if path.depth() == 1 && path.name() == Some(BUILD_SRC) {
                    return Err(LoadErrorKind::ReservedName.into());
                }
                let dir = path.segments().fold(root.to_path_buf(), |dir, segment| dir.join(segment));
                let tree_path = identity(&build, &path);
                match located.entry((tree_path.depth(), tree_path)) {
                    Entry::Vacant(entry) => {
                        entry.insert(dir);
                    }
                    Entry::Occupied(_) if path == Path::ROOT && build != Path::ROOT => {
                        let build = build.name().unwrap_or_default().to_owned();
                        return Err(IncludedBuildError::ProjectName { dir: root, name: build }.into());
                    }
                    Entry::Occupied(_) => {}
                }
            }
            roots.push((build, name));
        }
        let (path, dir): (TiVec<ProjectId, Path>, TiVec<ProjectId, PathBuf>) =
            located.into_iter().map(|((_, path), dir)| (path, dir)).unzip();
        let builds = roots
            .into_iter()
            .filter_map(|(build, name)| Some((find(&path, &build)?, name)))
            .collect();
        Ok(Self { builds, path, dir })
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
            .map(|(id, dir)| (dir, name(&self.path[id], id, &self.builds)))
    }

    pub(crate) fn into_root_name(self) -> String {
        self.builds.into_iter().next().map(|(_, name)| name).unwrap_or_default()
    }

    pub(crate) fn into_projects(
        self,
        default_tasks: TiVec<ProjectId, Vec<String>>,
        rules: TiVec<ProjectId, Vec<&'static str>>,
        status: TiVec<ProjectId, &'static str>,
    ) -> Projects {
        let Self { builds, path, dir } = self;
        debug_assert!(path.len() == dir.len() && path.len() == default_tasks.len());
        debug_assert_eq!(path.first(), Some(&Path::ROOT));
        let parent: TiVec<ProjectId, Option<ProjectId>> = path
            .iter_enumerated()
            .map(|(id, child)| {
                let root = builds.iter().any(|&(root, _)| root == id);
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
            builds,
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

pub fn included_builds(projects: &Projects) -> impl Iterator<Item = ProjectId> {
    projects.builds.iter().skip(1).map(|&(root, _)| root)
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

fn identity(build: &Path, local: &Path) -> Path {
    Path::parse(&format!("{build}{local}")).expect("a build path is never empty")
}

fn name<'a>(path: &'a Path, id: ProjectId, builds: &'a [(ProjectId, String)]) -> &'a str {
    builds
        .iter()
        .find(|(root, _)| *root == id)
        .map_or_else(|| path.name().unwrap_or_default(), |(_, name)| name.as_str())
}

fn find(paths: &TiSlice<ProjectId, Path>, path: &Path) -> Option<ProjectId> {
    paths
        .binary_search_by(|probe| (probe.depth(), probe).cmp(&(path.depth(), path)))
        .ok()
}
