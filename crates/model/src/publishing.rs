use std::path::PathBuf;

use serde::Deserialize;
use strum::{Display, IntoStaticStr};
use typed_index_collections::{TiSlice, TiVec};

use super::{
    ConfigurationId, Configurations, FilePattern, IvyRepository, ProjectId, PublicationId, RepositoryId, TaskId,
    config::{GRADLE_ARTIFACT_PATTERN, IDENTIFIER_CHARACTERS, JAVA_VARIANTS, MODULE_SEPARATOR},
    name::TaskType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, IntoStaticStr, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationKind {
    Maven,
    Ivy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Component {
    Java,
}

impl Component {
    pub fn variants(
        self,
        configurations: &Configurations,
        project: ProjectId,
    ) -> impl Iterator<Item = ConfigurationId> {
        let names = match self {
            Self::Java => JAVA_VARIANTS,
        };
        names
            .into_iter()
            .filter_map(move |name| configurations.of(project).find(|&id| configurations[id].name() == name))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::Display)]
#[display("{group}{MODULE_SEPARATOR}{artifact}{MODULE_SEPARATOR}{version}")]
pub struct Coordinates<'a> {
    pub group: &'a str,
    pub artifact: &'a str,
    pub version: &'a str,
}

#[derive(Debug)]
pub(crate) struct Identity {
    group: String,
    artifact: String,
    version: String,
}

impl Identity {
    pub(crate) const fn new(group: String, artifact: String, version: String) -> Self {
        Self {
            group,
            artifact,
            version,
        }
    }

    #[must_use]
    pub fn coordinates(&self) -> Coordinates<'_> {
        Coordinates {
            group: &self.group,
            artifact: &self.artifact,
            version: &self.version,
        }
    }
}

#[derive(Debug)]
pub struct Publication {
    project: ProjectId,
    name: String,
    kind: PublicationKind,
    component: Option<Component>,
    signing: Option<bool>,
    identity: Identity,
}

impl Publication {
    pub(crate) fn new(
        (project, name, kind): (ProjectId, String, PublicationKind),
        (component, signing): (Option<Component>, Option<bool>),
        identity: Identity,
    ) -> Self {
        Self {
            project,
            name,
            kind,
            component,
            signing,
            identity,
        }
    }

    #[must_use]
    pub const fn signing(&self) -> Option<bool> {
        self.signing
    }

    #[must_use]
    pub const fn project(&self) -> ProjectId {
        self.project
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn kind(&self) -> PublicationKind {
        self.kind
    }

    #[must_use]
    pub const fn component(&self) -> Option<Component> {
        self.component
    }

    #[must_use]
    pub fn coordinates(&self) -> Coordinates<'_> {
        self.identity.coordinates()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepositoryRoot {
    Directory(PathBuf),
    MavenLocal,
    Ivy(IvyRepository),
}

#[derive(Debug)]
pub struct PublishingRepository {
    project: ProjectId,
    name: String,
    root: RepositoryRoot,
}

impl PublishingRepository {
    pub(crate) const fn new(project: ProjectId, name: String, root: RepositoryRoot) -> Self {
        Self { project, name, root }
    }

    #[must_use]
    pub const fn project(&self) -> ProjectId {
        self.project
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn root(&self) -> &RepositoryRoot {
        &self.root
    }

    #[must_use]
    pub const fn kind(&self) -> PublicationKind {
        match self.root {
            RepositoryRoot::Directory(_) | RepositoryRoot::MavenLocal => PublicationKind::Maven,
            RepositoryRoot::Ivy(_) => PublicationKind::Ivy,
        }
    }
}

#[derive(Debug, Default)]
pub struct Publications {
    declared: TiVec<PublicationId, Publication>,
    repositories: TiVec<RepositoryId, PublishingRepository>,
    implicit: TiVec<ProjectId, Identity>,
}

impl Publications {
    pub(crate) fn new(
        declared: TiVec<PublicationId, Publication>,
        repositories: TiVec<RepositoryId, PublishingRepository>,
        implicit: TiVec<ProjectId, Identity>,
    ) -> Self {
        debug_assert!(declared.iter().is_sorted_by_key(Publication::project));
        debug_assert!(repositories.iter().is_sorted_by_key(PublishingRepository::project));
        Self {
            declared,
            repositories,
            implicit,
        }
    }

    #[must_use]
    pub fn get(&self, id: PublicationId) -> &Publication {
        &self.declared[id]
    }

    #[must_use]
    pub fn repository(&self, id: RepositoryId) -> &PublishingRepository {
        &self.repositories[id]
    }

    #[must_use]
    pub fn publishes_metadata(&self, id: PublicationId) -> bool {
        let publication = &self.declared[id];
        let standard = |repository: RepositoryId| match &self.repositories[repository].root {
            RepositoryRoot::Ivy(ivy) => ivy.artifact_patterns == [GRADLE_ARTIFACT_PATTERN],
            RepositoryRoot::Directory(_) | RepositoryRoot::MavenLocal => true,
        };
        publication.component.is_some()
            && (publication.kind == PublicationKind::Maven || self.repositories_of(publication.project).all(standard))
    }

    #[must_use]
    pub fn implicit(&self, project: ProjectId) -> Coordinates<'_> {
        self.implicit[project].coordinates()
    }

    pub fn of(&self, project: ProjectId) -> impl Iterator<Item = PublicationId> {
        owned_by(&self.declared, project, Publication::project)
    }

    pub(crate) fn repositories_of(&self, project: ProjectId) -> impl Iterator<Item = RepositoryId> {
        owned_by(&self.repositories, project, PublishingRepository::project)
    }
}

#[must_use]
pub fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || IDENTIFIER_CHARACTERS.contains(character))
}

fn owned_by<K: From<usize> + Into<usize>, T>(
    items: &TiSlice<K, T>,
    project: ProjectId,
    owner: impl Fn(&T) -> ProjectId,
) -> impl Iterator<Item = K> {
    let start: usize = items.partition_point(|item| owner(item) < project).into();
    let end: usize = items.partition_point(|item| owner(item) <= project).into();
    (start..end).map(K::from)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Publish {
    pub publication: PublicationId,
    pub descriptor: TaskId,
    pub metadata: Option<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishingAction {
    GenerateMavenPom(PublicationId, FilePattern),
    GenerateIvyDescriptor(PublicationId, FilePattern),
    GenerateModuleMetadata(PublicationId, FilePattern),
    PublishToMavenLocal(Publish),
    PublishToMavenRepository(Publish, RepositoryId),
    PublishToIvyRepository(Publish, RepositoryId),
    Sign(Publish),
}

impl PublishingAction {
    pub(crate) const fn output(&self) -> Option<&FilePattern> {
        match self {
            Self::GenerateMavenPom(_, output)
            | Self::GenerateIvyDescriptor(_, output)
            | Self::GenerateModuleMetadata(_, output) => Some(output),
            Self::PublishToMavenLocal(_)
            | Self::PublishToMavenRepository(..)
            | Self::PublishToIvyRepository(..)
            | Self::Sign(_) => None,
        }
    }

    pub(crate) const fn is_untracked(&self) -> bool {
        matches!(self, Self::GenerateIvyDescriptor(..) | Self::GenerateModuleMetadata(..))
    }

    pub(crate) const fn task_type(&self) -> TaskType {
        match self {
            Self::GenerateMavenPom(..) => TaskType::GenerateMavenPom,
            Self::GenerateIvyDescriptor(..) => TaskType::GenerateIvyDescriptor,
            Self::GenerateModuleMetadata(..) => TaskType::GenerateModuleMetadata,
            Self::PublishToMavenLocal(_) => TaskType::PublishToMavenLocal,
            Self::PublishToMavenRepository(..) => TaskType::PublishToMavenRepository,
            Self::PublishToIvyRepository(..) => TaskType::PublishToIvyRepository,
            Self::Sign(_) => TaskType::Sign,
        }
    }
}
