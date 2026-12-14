mod management;
mod request;

use std::ops::Range;

use itertools::Itertools;
use miette::SourceSpan;
use serde::Deserialize;
use strum::{Display, EnumIter, EnumString};
use toml::Spanned;

pub use management::PluginManagementFile;
pub use request::requests;

use super::{
    Catalog, CatalogPlugin, LoadError, LoadErrorKind, ModuleDependency, ReferenceError,
    config::{
        self, ARCHIVE_NAME_SEPARATOR, BUILD_RULE_DESCRIPTION, CLEAN_RULE_DESCRIPTION, CORE_NAMESPACE, CORE_VERSION,
        DEFAULT_STATUS, DISTS_DIRECTORY, INTEGRATION_STATUS, JAR_EXTENSION, LIBS_DIRECTORY, PLUGIN_ID_SEPARATOR,
    },
    dependencies::{BuildscriptFile, DependencyNotation, RepositoryFile, ScriptFile},
    dependency::{PluginError, PluginRequest},
    error::Source,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct BaseFile {
    archives_name: Option<String>,
    libs_directory: Option<String>,
    dists_directory: Option<String>,
}

impl BaseFile {
    pub(crate) fn archive(
        &self,
        (name, version): (&str, Option<&str>),
        (extension, classifier): (&str, Option<&str>),
        java: bool,
    ) -> String {
        let directory = if java && extension == JAR_EXTENSION {
            self.libs_directory.as_deref().unwrap_or(LIBS_DIRECTORY)
        } else {
            self.dists_directory.as_deref().unwrap_or(DISTS_DIRECTORY)
        };
        let name = self.archives_name.as_deref().unwrap_or(name);
        let parts = [Some(name), version, classifier].into_iter().flatten();
        let parts = parts.filter(|part| !part.is_empty()).format(ARCHIVE_NAME_SEPARATOR);
        format!("{directory}/{parts}.{extension}")
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum PluginSpec {
    Id(String),
    Alias {
        alias: String,
        apply: Option<bool>,
    },
    Request {
        id: String,
        version: Option<String>,
        apply: Option<bool>,
    },
}

type Requested = (String, Option<String>, bool);

impl PluginSpec {
    fn requested(self, catalog: &Catalog) -> Result<Requested, Rejected> {
        match self {
            Self::Id(id) => Ok((id, None, true)),
            Self::Request { id, version, apply } => Ok((id, version, apply.unwrap_or(true))),
            Self::Alias { alias, apply } => match catalog.plugin(&alias) {
                None => Err(Rejected::Unresolved(alias)),
                Some(CatalogPlugin { id, version }) => Ok((
                    id.as_str().to_owned(),
                    Some(version.as_str()).filter(|version| !version.is_empty()).map(str::to_owned),
                    apply.unwrap_or(true),
                )),
            },
        }
    }

    fn id<'a>(&'a self, catalog: &'a Catalog) -> Option<&'a str> {
        match self {
            Self::Id(id) | Self::Request { id, .. } => Some(id.as_str()),
            Self::Alias { alias, .. } => catalog.plugin(alias).map(|plugin| plugin.id.as_str()),
        }
    }
}

pub fn requested(spec: Spanned<PluginSpec>, catalog: &Catalog) -> Result<Plugin, (Rejected, SourceSpan)> {
    let span = spec.span().into();
    let rejected = match spec.into_inner().requested(catalog) {
        Ok((id, version, _)) => match (core(&id), version) {
            (Some(plugin), None) => return Ok(plugin),
            (Some(_), Some(_)) => PluginError::Core(id, CORE_VERSION),
            (None, _) => PluginError::Unknown(id),
        },
        Err(rejected) => return Err((rejected, span)),
    };
    Err((Rejected::Plugin(rejected), span))
}

fn core(id: &str) -> Option<Plugin> {
    id.strip_prefix(CORE_NAMESPACE)
        .and_then(|name| name.strip_prefix(PLUGIN_ID_SEPARATOR))
        .unwrap_or(id)
        .parse()
        .ok()
}

pub enum Rejected {
    Plugin(PluginError),
    Unresolved(String),
    Reference(ReferenceError),
}

impl Rejected {
    pub fn into_error(self, src: Source, span: SourceSpan) -> LoadErrorKind {
        match self {
            Self::Plugin(reason) => LoadErrorKind::Plugin {
                reason: reason.to_string(),
                src,
                span,
            },
            Self::Unresolved(name) => LoadErrorKind::UnresolvedReference { name, src, span },
            Self::Reference(reason) => LoadErrorKind::Reference { reason, src, span },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Convention {
    CleanRule,
    IntegrationStatus,
    JvmEcosystem,
    JavaComponent,
    Publishing,
    MavenPublications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Feature {
    JavadocJar,
    SourcesJar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, EnumIter, Display)]
#[strum(serialize_all = "kebab-case")]
pub(crate) enum Plugin {
    Base,
    JvmEcosystem,
    Java,
    Application,
    Publishing,
    MavenPublish,
}

impl Plugin {
    pub(crate) const fn rules(self) -> &'static [&'static str] {
        match self {
            Self::Base => &[CLEAN_RULE_DESCRIPTION, BUILD_RULE_DESCRIPTION],
            Self::JvmEcosystem | Self::Java | Self::Application | Self::Publishing | Self::MavenPublish => &[],
        }
    }

    pub(crate) const fn applied(self) -> &'static [Self] {
        match self {
            Self::Base => &[Self::Base],
            Self::JvmEcosystem => &[Self::JvmEcosystem],
            Self::Java => &[Self::Base, Self::JvmEcosystem, Self::Java],
            Self::Application => &[Self::Base, Self::JvmEcosystem, Self::Java, Self::Application],
            Self::Publishing => &[Self::Publishing],
            Self::MavenPublish => &[Self::Publishing, Self::MavenPublish],
        }
    }

    pub(crate) const fn applies(self, convention: Convention) -> bool {
        match (self, convention) {
            (Self::Base, Convention::CleanRule | Convention::IntegrationStatus)
            | (Self::JvmEcosystem, Convention::JvmEcosystem)
            | (Self::Java, Convention::JavaComponent)
            | (Self::Publishing, Convention::Publishing)
            | (Self::MavenPublish, Convention::MavenPublications) => true,
            (
                Self::Base
                | Self::JvmEcosystem
                | Self::Java
                | Self::Application
                | Self::Publishing
                | Self::MavenPublish,
                _,
            ) => false,
        }
    }
}

pub fn extension(name: &str, span: Range<usize>, src: Source) -> LoadError {
    LoadErrorKind::UnresolvedReference {
        name: name.to_owned(),
        src,
        span: span.into(),
    }
    .into()
}

pub fn applying(mut applied: Vec<Plugin>, plugin: Plugin) -> Vec<Plugin> {
    plugin.applied().iter().for_each(|&plugin| {
        if !applied.contains(&plugin) {
            applied.push(plugin);
        }
    });
    applied
}

pub fn status(plugins: &[Plugin]) -> &'static str {
    if plugins
        .iter()
        .any(|plugin| plugin.applies(Convention::IntegrationStatus))
    {
        INTEGRATION_STATUS
    } else {
        DEFAULT_STATUS
    }
}
