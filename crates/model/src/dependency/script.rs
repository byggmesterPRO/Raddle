use std::fmt::{self, Write};

use raddle_rows::Rows;
use thiserror::Error;
use typed_index_collections::TiVec;

use super::{
    ConfigurationId, ProjectId, Repository,
    config::{
        CORE_NAMESPACE, CORE_SOURCE, MODULE_SEPARATOR, NOT_CORE, PLUGIN_ID_SEPARATOR, PLUGIN_MARKER_SUFFIX,
        REPOSITORIES_SOURCE, SEARCHED, UNVERSIONED,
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
    #[error("Plugin '{0}' is a core Gradle plugin, {1}")]
    Core(String, &'static str),
    #[error("plugin id '' is invalid: cannot be null or empty")]
    EmptyId,
    #[error("plugin version '' is invalid: cannot be null or empty")]
    EmptyVersion,
    #[error("Plugin with id '{0}' was already requested at line {1}")]
    Duplicate(String, usize),
    #[error("Cannot provide multiple default versions for the same plugin.")]
    DefaultVersion,
    #[error("Cannot apply a plugin from within a pluginManagement block.")]
    ManagementApply,
    #[error("Invalid format: '{0}'. {1}")]
    Module(String, &'static str),
    #[error("{0}")]
    NotFound(String),
    #[error("An exception occurred applying plugin request {0}")]
    Apply(String, #[source] Unrunnable),
}

#[derive(Debug, Error)]
#[error("Raddle runs no plugin implementation from the buildscript classpath, so plugin '{0}' cannot be applied.")]
pub struct Unrunnable(String);

#[derive(Debug)]
pub struct PluginRequest {
    id: String,
    version: Option<String>,
    artifact: Option<String>,
    apply: bool,
}

impl PluginRequest {
    pub(crate) const fn new(id: String, (version, artifact): (Option<String>, Option<String>), apply: bool) -> Self {
        Self {
            id,
            version,
            artifact,
            apply,
        }
    }

    pub(crate) fn marker(&self) -> Option<impl fmt::Display> {
        let version = self.version.as_deref();
        (self.artifact.is_some() || version.is_some()).then(|| {
            fmt::from_fn(move |f| match &self.artifact {
                Some(artifact) => f.write_str(artifact),
                None => write!(
                    f,
                    "{0}{MODULE_SEPARATOR}{0}{PLUGIN_MARKER_SUFFIX}{MODULE_SEPARATOR}{1}",
                    self.id,
                    version.unwrap_or_default()
                ),
            })
        })
    }

    pub(crate) fn not_found(&self, searched: &[String]) -> PluginError {
        let core = fmt::from_fn(|f| match self.id.rsplit_once(PLUGIN_ID_SEPARATOR) {
            Some((namespace, _)) if namespace != CORE_NAMESPACE => {
                write!(f, "plugin is not in '{CORE_NAMESPACE}' namespace")
            }
            Some(_) | None => f.write_str(NOT_CORE),
        });
        let reason = fmt::from_fn(|f| match self.marker() {
            Some(marker) => write!(f, "could not resolve plugin artifact '{marker}'"),
            None => f.write_str(UNVERSIONED),
        });
        let detail = fmt::from_fn(|f| match self.marker() {
            Some(_) => {
                write!(f, "\n  {SEARCHED}")?;
                searched
                    .iter()
                    .try_for_each(|repository| write!(f, "\n    {repository}"))
            }
            None => Ok(()),
        });
        PluginError::NotFound(format!(
            "Plugin {self} was not found in any of the following sources:\n\n- {CORE_SOURCE} ({core})\n- {REPOSITORIES_SOURCE} ({reason}){detail}"
        ))
    }

    pub fn applying(&self) -> Result<(), PluginError> {
        if self.apply {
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

#[derive(Debug)]
pub(crate) struct Scripts {
    repositories: Rows<ProjectId, Repository>,
    names: Rows<ProjectId, String>,
    plugins: TiVec<ProjectId, usize>,
    requests: Rows<ProjectId, PluginRequest>,
    searched: Vec<String>,
}

impl Scripts {
    pub(crate) const fn new(
        (repositories, names): (Rows<ProjectId, Repository>, Rows<ProjectId, String>),
        plugins: TiVec<ProjectId, usize>,
        requests: Rows<ProjectId, PluginRequest>,
        searched: Vec<String>,
    ) -> Self {
        Self {
            repositories,
            names,
            plugins,
            requests,
            searched,
        }
    }

    pub(crate) fn repositories(&self, project: ProjectId, script: Script) -> (&[Repository], &[String]) {
        let (repositories, names) = (self.repositories.get(project), self.names.get(project));
        let skipped = match script {
            Script::Classpath => 0,
            Script::Marker => repositories.len() - self.plugins[project],
        };
        (&repositories[skipped..], &names[skipped..])
    }

    pub(crate) fn plugins(
        &self,
        project: ProjectId,
        classpath: ConfigurationId,
    ) -> impl Iterator<Item = (&PluginRequest, ConfigurationId)> {
        let first = usize::from(classpath) + 1;
        self.requests
            .get(project)
            .iter()
            .zip((first..).map(ConfigurationId::from))
    }

    pub(crate) fn unresolved(&self, request: &PluginRequest) -> PluginError {
        request.not_found(&self.searched)
    }
}
