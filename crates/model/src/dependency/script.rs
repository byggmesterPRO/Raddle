use std::fmt::{self, Write};

use raddle_rows::Rows;
use thiserror::Error;
use typed_index_collections::TiVec;

use super::{
    ConfigurationId, Content, Exclusive, IvyRepository, IvyRoot, ProjectId, Repository,
    config::{
        CORE_NAMESPACE, CORE_SOURCE, DIFFERENT_ON_CLASSPATH, EXCLUSIVE_PLUGIN_REPOSITORIES, FILE_SCHEME, GOOGLE_URL,
        MAVEN_CENTRAL_URL, MODULE_SEPARATOR, NOT_CORE, NOT_FOUND, NOT_IN_NAMESPACE, PATH_SEPARATORS,
        PLUGIN_ID_SEPARATOR, PLUGIN_MARKER_SUFFIX, PLUGIN_PORTAL_URL, REPOSITORIES_SOURCE, SEARCHED,
        UNKNOWN_ON_CLASSPATH, UNRESOLVED_ARTIFACT, UNRUNNABLE, UNVERSIONED, URI_SEPARATOR,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Script {
    Classpath,
    Marker,
}

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("Plugin with id '{0}' not found.")]
    Unknown(String),
    #[error("plugin id '{0}' is invalid: {1}")]
    Id(String, String),
    #[error("plugin version '' is invalid: {0}")]
    Version(&'static str),
    #[error("Plugin with id '{0}' was already requested at line {1}")]
    Duplicate(String, usize),
    #[error("Cannot provide multiple default versions for the same plugin.")]
    DefaultVersion,
    #[error("Cannot apply a plugin from within a pluginManagement block.")]
    ManagementApply,
    #[error("Invalid format: '{0}'. {1}")]
    Module(String, &'static str),
    #[error("{EXCLUSIVE_PLUGIN_REPOSITORIES}")]
    Exclusive,
    #[error("Error resolving plugin {0}")]
    Resolving(String, #[source] InvalidRequest),
    #[error("{0}")]
    NotFound(String),
    #[error("An exception occurred applying plugin request {0}")]
    Apply(String, #[source] Unrunnable),
}

#[derive(Debug, Error)]
pub enum InvalidRequest {
    #[error("Plugin '{0}' is a core Gradle plugin, {1}")]
    Core(String, &'static str),
    #[error("{UNKNOWN_ON_CLASSPATH}")]
    Unknown,
    #[error("{DIFFERENT_ON_CLASSPATH} ({0}).")]
    Different(String),
}

#[derive(Debug, Error)]
#[error("{UNRUNNABLE} '{0}' cannot be applied.")]
pub struct Unrunnable(String);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Resolution {
    Core,
    Unversioned,
    Marker,
    Classpath(bool),
    Clarified(&'static str),
    Module(&'static str),
    Unknown,
    Different(String),
}

#[derive(Debug)]
pub(crate) struct PluginRequest {
    id: String,
    version: Option<String>,
    original: Option<String>,
    artifact: Option<String>,
    apply: bool,
    resolution: Resolution,
}

impl PluginRequest {
    pub(crate) fn new(
        id: String,
        (original, version, artifact): (Option<String>, Option<String>, Option<String>),
        (apply, resolution): (bool, Resolution),
    ) -> Self {
        Self {
            id,
            version,
            original,
            artifact,
            apply,
            resolution,
        }
    }

    pub(crate) const fn is_marker(&self) -> bool {
        matches!(self.resolution, Resolution::Marker)
    }

    fn version(&self) -> Option<&str> {
        match self.resolution {
            Resolution::Marker => self
                .artifact
                .as_deref()
                .and_then(|artifact| artifact.split(MODULE_SEPARATOR).nth(2))
                .or(self.version.as_deref()),
            Resolution::Classpath(versioned) => self.original.as_deref().filter(|_| versioned),
            Resolution::Core
            | Resolution::Unversioned
            | Resolution::Clarified(_)
            | Resolution::Module(_)
            | Resolution::Unknown
            | Resolution::Different(_) => None,
        }
    }

    pub(crate) fn on_classpath(&mut self, ancestor: Option<&Self>) {
        let Some(ancestor) = ancestor.filter(|_| matches!(self.resolution, Resolution::Marker | Resolution::Unversioned))
        else {
            return;
        };
        self.resolution = match (self.original.as_deref(), ancestor.version()) {
            (None, _) => Resolution::Classpath(false),
            (Some(_), None) => Resolution::Unknown,
            (Some(requested), Some(existing)) if requested == existing => Resolution::Classpath(true),
            (Some(_), Some(existing)) => Resolution::Different(existing.to_owned()),
        };
    }

    const fn loaded(&self) -> bool {
        matches!(self.resolution, Resolution::Marker | Resolution::Classpath(_))
    }

    pub(crate) fn provides(&self, request: &Self) -> bool {
        self.loaded() && self.id == request.id
    }

    fn rejection(&self) -> Option<PluginError> {
        let invalid = match &self.resolution {
            Resolution::Clarified(clarification) => InvalidRequest::Core(self.id.as_str().to_owned(), *clarification),
            Resolution::Unknown => InvalidRequest::Unknown,
            Resolution::Different(existing) => InvalidRequest::Different(existing.as_str().to_owned()),
            Resolution::Module(problem) => {
                return Some(PluginError::Module(self.artifact.as_deref().unwrap_or_default().to_owned(), *problem));
            }
            Resolution::Core | Resolution::Unversioned | Resolution::Marker | Resolution::Classpath(_) => return None,
        };
        Some(PluginError::Resolving(self.to_string(), invalid))
    }

    fn not_found(&self, (repositories, names): (&[Repository], &[String])) -> PluginError {
        let core = fmt::from_fn(|f| match self.id.rsplit_once(PLUGIN_ID_SEPARATOR) {
            Some((namespace, _)) if namespace != CORE_NAMESPACE => f.write_str(NOT_IN_NAMESPACE),
            Some(_) | None => f.write_str(NOT_CORE),
        });
        let reason = fmt::from_fn(|f| match (&self.artifact, &self.version) {
            (Some(artifact), _) => write!(f, "{UNRESOLVED_ARTIFACT} '{artifact}'"),
            (None, Some(version)) => write!(
                f,
                "{UNRESOLVED_ARTIFACT} '{0}{MODULE_SEPARATOR}{0}{PLUGIN_MARKER_SUFFIX}{MODULE_SEPARATOR}{version}'",
                self.id
            ),
            (None, None) => f.write_str(UNVERSIONED),
        });
        let detail = fmt::from_fn(|f| {
            if self.resolution == Resolution::Unversioned {
                return Ok(());
            }
            write!(f, "\n  {SEARCHED}")?;
            repositories
                .iter()
                .zip(names)
                .try_for_each(|(repository, name)| write!(f, "\n    {}", described(repository, name)))
        });
        PluginError::NotFound(format!(
            "Plugin {self} {NOT_FOUND}\n\n- {CORE_SOURCE} ({core})\n- {REPOSITORIES_SOURCE} ({reason}){detail}"
        ))
    }

    fn applying(&self) -> Result<(), PluginError> {
        if self.apply && self.loaded() {
            Err(PluginError::Apply(self.to_string(), Unrunnable(self.id.as_str().to_owned())))
        } else {
            Ok(())
        }
    }
}

impl fmt::Display for PluginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[id: '{}'", self.id)?;
        if let Some(version) = &self.version {
            write!(f, ", version: '{version}'")?;
        }
        if let Some(artifact) = &self.artifact {
            write!(f, ", artifact: '{artifact}'")?;
        }
        if !self.apply {
            f.write_str(", apply: false")?;
        }
        f.write_char(']')
    }
}

fn described<'a>(repository: &'a Repository, name: &'a str) -> impl fmt::Display + 'a {
    fmt::from_fn(move |f| {
        let path = match repository {
            Repository::Remote(url, _) if [MAVEN_CENTRAL_URL, GOOGLE_URL, PLUGIN_PORTAL_URL].contains(&url.as_str()) => {
                return f.write_str(name);
            }
            Repository::Remote(url, _)
            | Repository::Ivy(IvyRepository {
                root: IvyRoot::Url(url),
                ..
            }) => return write!(f, "{name}({url})"),
            Repository::FlatDir(dirs) => {
                write!(f, "{name}(")?;
                dirs.iter().enumerate().try_for_each(|(index, dir)| {
                    let separator = if index == 0 { "" } else { ", " };
                    write!(f, "{separator}{}", dir.display())
                })?;
                return f.write_char(')');
            }
            Repository::MavenLocal => return f.write_str(name),
            Repository::Maven(path)
            | Repository::Ivy(IvyRepository {
                root: IvyRoot::Path(path),
                ..
            }) => path.to_string_lossy(),
        };
        write!(f, "{name}({FILE_SCHEME}")?;
        path.split(PATH_SEPARATORS)
            .filter(|part| !part.is_empty())
            .try_for_each(|part| write!(f, "{part}{URI_SEPARATOR}"))?;
        f.write_char(')')
    })
}

#[derive(Debug)]
pub(crate) struct Scripts {
    repositories: Rows<ProjectId, Repository>,
    names: Rows<ProjectId, String>,
    contents: Rows<ProjectId, Content>,
    plugins: TiVec<ProjectId, usize>,
    requests: Rows<ProjectId, PluginRequest>,
    exclusive: Vec<Exclusive>,
}

impl Scripts {
    pub(crate) fn new(
        (repositories, names, contents): (Rows<ProjectId, Repository>, Rows<ProjectId, String>, Rows<ProjectId, Content>),
        plugins: TiVec<ProjectId, usize>,
        requests: Rows<ProjectId, PluginRequest>,
        exclusive: Vec<Exclusive>,
    ) -> Self {
        Self {
            repositories,
            names,
            contents,
            plugins,
            requests,
            exclusive,
        }
    }

    fn skipped(&self, project: ProjectId, script: Script) -> usize {
        match script {
            Script::Classpath => 0,
            Script::Marker => self.repositories.get(project).len() - self.plugins[project],
        }
    }

    pub(crate) fn repositories(&self, project: ProjectId, script: Script) -> (&[Repository], &[String]) {
        let skipped = self.skipped(project, script);
        (&self.repositories.get(project)[skipped..], &self.names.get(project)[skipped..])
    }

    pub(crate) fn content(&self, project: ProjectId, script: Script) -> (&[Content], &[Exclusive]) {
        let exclusive = if self.plugins[project] > 0 { &self.exclusive[..] } else { &[] };
        (&self.contents.get(project)[self.skipped(project, script)..], exclusive)
    }

    pub(crate) fn resolve(
        &self,
        (project, classpath): (ProjectId, ConfigurationId),
        mut found: impl FnMut(ConfigurationId) -> bool,
    ) -> Result<(), PluginError> {
        let plugins = self.plugins[project];
        if plugins > 0 && !self.exclusive.is_empty() && self.repositories.get(project).len() > plugins {
            return Err(PluginError::Exclusive);
        }
        let searched = self.repositories(project, Script::Marker);
        let mut markers = (usize::from(classpath) + 1..).map(ConfigurationId::from);
        self.requests.get(project).iter().try_for_each(|request| {
            if let Some(rejection) = request.rejection() {
                return Err(rejection);
            }
            let missing = match request.resolution {
                Resolution::Unversioned => true,
                Resolution::Marker => markers.next().is_some_and(|marker| !found(marker)),
                Resolution::Core
                | Resolution::Classpath(_)
                | Resolution::Clarified(_)
                | Resolution::Module(_)
                | Resolution::Unknown
                | Resolution::Different(_) => false,
            };
            if missing { Err(request.not_found(searched)) } else { Ok(()) }
        })
    }

    pub(crate) fn apply(&self, project: ProjectId) -> Result<(), PluginError> {
        self.requests.get(project).iter().try_for_each(PluginRequest::applying)
    }
}
