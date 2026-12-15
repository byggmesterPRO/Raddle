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
        self, ARCHIVE_NAME_SEPARATOR, BUILD_RULE_DESCRIPTION, CLEAN_RULE_DESCRIPTION, CORE_NAMESPACE, DEFAULT_STATUS,
        DISTS_DIRECTORY, ID_CHARACTERS, ID_DOUBLE, ID_DOUBLE_SEPARATOR, ID_EDGE, ID_EMPTY, ID_PUNCTUATION,
        INTEGRATION_STATUS, JAR_EXTENSIONS, JAVA_WITH_PLATFORM, LIBS_DIRECTORY, PLATFORM_WITH_JAVA,
        PLUGIN_ID_SEPARATOR,
    },
    dependencies::{BuildscriptFile, DependencyNotation, ExclusiveFile, RepositoryFile, ScriptFile},
    dependency::{Exclusive, PluginError},
    error::Source,
    publishing::PublicationKind,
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
        (project, base_name, version): (&str, Option<&str>, Option<&str>),
        (extension, classifier): (&str, Option<&str>),
        java: bool,
    ) -> String {
        let directory = if java && JAR_EXTENSIONS.contains(&extension) {
            self.libs_directory.as_deref().unwrap_or(LIBS_DIRECTORY)
        } else {
            self.dists_directory.as_deref().unwrap_or(DISTS_DIRECTORY)
        };
        let name = base_name.or(self.archives_name.as_deref()).unwrap_or(project);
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

impl PluginSpec {
    fn requested(self, catalog: &Catalog) -> Result<(String, Option<String>, bool), Rejected> {
        let (id, version, apply) = match self {
            Self::Id(id) => (id, None, true),
            Self::Request { id, version, apply } => (id, version, apply.unwrap_or(true)),
            Self::Alias { alias, apply } => match catalog.plugin(&alias) {
                None => return Err(Rejected::Unresolved(alias)),
                Some(CatalogPlugin { id, version }) => (
                    id.as_str().to_owned(),
                    Some(version.as_str())
                        .filter(|version| !version.is_empty())
                        .map(str::to_owned),
                    apply.unwrap_or(true),
                ),
            },
        };
        validated(&id).map_err(Rejected::Plugin)?;
        match version.as_deref() {
            Some("") => Err(Rejected::Plugin(PluginError::Version(ID_EMPTY))),
            Some(_) | None => Ok((id, version, apply)),
        }
    }
}

pub fn applied(id: Spanned<String>) -> Result<Plugin, (Rejected, SourceSpan)> {
    let span = id.span().into();
    let id = id.into_inner();
    core(&id).ok_or((Rejected::Plugin(PluginError::Unknown(id)), span))
}

fn core(id: &str) -> Option<Plugin> {
    id.strip_prefix(CORE_NAMESPACE)
        .and_then(|name| name.strip_prefix(PLUGIN_ID_SEPARATOR))
        .unwrap_or(id)
        .parse()
        .ok()
}

fn validated(id: &str) -> Result<(), PluginError> {
    let invalid = |reason: String| Err(PluginError::Id(id.to_owned(), reason));
    let separator = PLUGIN_ID_SEPARATOR;
    if id.is_empty() {
        invalid(ID_EMPTY.to_owned())
    } else if id.starts_with(separator) || id.ends_with(separator) {
        invalid(ID_EDGE.to_owned())
    } else if id.contains(ID_DOUBLE_SEPARATOR) {
        invalid(ID_DOUBLE.to_owned())
    } else if let Some(character) = id
        .chars()
        .find(|character| !character.is_ascii_alphanumeric() && !ID_PUNCTUATION.contains(*character))
    {
        invalid(format!(
            "Plugin id contains invalid char '{character}' (only {ID_CHARACTERS} characters are valid)"
        ))
    } else {
        Ok(())
    }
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
    IvyPublications,
}

impl Convention {
    pub(crate) const fn publications(kind: PublicationKind) -> Self {
        match kind {
            PublicationKind::Maven => Self::MavenPublications,
            PublicationKind::Ivy => Self::IvyPublications,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, EnumIter, Display)]
#[strum(serialize_all = "kebab-case")]
pub(crate) enum Plugin {
    Base,
    JvmEcosystem,
    Java,
    JavaLibrary,
    JavaPlatform,
    Distribution,
    Application,
    War,
    Ear,
    Publishing,
    MavenPublish,
    IvyPublish,
    Signing,
}

impl Plugin {
    pub(crate) const fn rules(self) -> &'static [&'static str] {
        match self {
            Self::Base => &[CLEAN_RULE_DESCRIPTION, BUILD_RULE_DESCRIPTION],
            Self::JvmEcosystem
            | Self::Java
            | Self::JavaLibrary
            | Self::JavaPlatform
            | Self::Distribution
            | Self::Application
            | Self::War
            | Self::Ear
            | Self::Publishing
            | Self::MavenPublish
            | Self::IvyPublish
            | Self::Signing => &[],
        }
    }

    pub(crate) const fn applied(self) -> &'static [Self] {
        match self {
            Self::Base => &[Self::Base],
            Self::JvmEcosystem => &[Self::JvmEcosystem],
            Self::Java => &[Self::Base, Self::JvmEcosystem, Self::Java],
            Self::JavaLibrary => &[Self::Base, Self::JvmEcosystem, Self::Java, Self::JavaLibrary],
            Self::JavaPlatform => &[Self::Base, Self::JvmEcosystem, Self::JavaPlatform],
            Self::Distribution => &[Self::Base, Self::Distribution],
            Self::Application => &[
                Self::Base,
                Self::JvmEcosystem,
                Self::Java,
                Self::Distribution,
                Self::Application,
            ],
            Self::War => &[Self::Base, Self::JvmEcosystem, Self::Java, Self::War],
            Self::Ear => &[Self::Base, Self::JvmEcosystem, Self::Ear],
            Self::Publishing => &[Self::Publishing],
            Self::MavenPublish => &[Self::Publishing, Self::MavenPublish],
            Self::IvyPublish => &[Self::Publishing, Self::IvyPublish],
            Self::Signing => &[Self::Base, Self::Signing],
        }
    }

    pub(crate) const fn applies(self, convention: Convention) -> bool {
        match (self, convention) {
            (Self::Base, Convention::CleanRule | Convention::IntegrationStatus)
            | (Self::JvmEcosystem, Convention::JvmEcosystem)
            | (Self::Java, Convention::JavaComponent)
            | (Self::Publishing, Convention::Publishing)
            | (Self::MavenPublish, Convention::MavenPublications)
            | (Self::IvyPublish, Convention::IvyPublications) => true,
            (
                Self::Base
                | Self::JvmEcosystem
                | Self::Java
                | Self::JavaLibrary
                | Self::JavaPlatform
                | Self::Distribution
                | Self::Application
                | Self::War
                | Self::Ear
                | Self::Publishing
                | Self::MavenPublish
                | Self::IvyPublish
                | Self::Signing,
                _,
            ) => false,
        }
    }

    pub(crate) fn java_base(applied: &[Self]) -> bool {
        applied.iter().any(|plugin| matches!(plugin, Self::Java | Self::Ear))
    }

    pub(crate) fn conflict(self, applied: &[Self]) -> Option<&'static str> {
        let (java, platform) = (applied.contains(&Self::Java), applied.contains(&Self::JavaPlatform));
        match self {
            Self::JavaPlatform if java => Some(PLATFORM_WITH_JAVA),
            _ if platform && self.applied().contains(&Self::Java) => Some(JAVA_WITH_PLATFORM),
            _ => None,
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
