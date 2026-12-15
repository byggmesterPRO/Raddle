use std::collections::{BTreeMap, btree_map::Entry};

use serde::Deserialize;
use typed_index_collections::{TiSlice, TiVec};

use super::{
    Component, Convention, DevelopmentError, Identity, IvyRoot, LoadError, LoadErrorKind, Marker, Plugin, ProjectId,
    Projects, Properties, Publication, PublicationId, PublicationKind, Publications, PublishingRepository, Repository,
    RepositoryFile, RepositoryRoot, Scope,
    config::{
        COMPONENT_CONTAINER, DEFAULT_VERSION, GET, GROUP, IVY_PUBLICATION, JAVA_COMPONENT, MAVEN_PUBLICATION,
        PLUGIN_MARKER_MAVEN, PLUGIN_MARKER_SUFFIX, PLUGIN_MAVEN_PUBLICATION, PUBLICATION_TYPES, SET, VERSION,
    },
    is_identifier,
};

pub type Publishing<'a> = (
    &'a TiSlice<ProjectId, Vec<Plugin>>,
    TiVec<ProjectId, Option<PublishingFile>>,
    &'a Properties,
    &'a TiSlice<ProjectId, (String, String)>,
);

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishingFile {
    #[serde(default)]
    publications: BTreeMap<String, PublicationFile>,
    #[serde(default)]
    repositories: Vec<RepositoryFile>,
    #[serde(skip)]
    signing: Option<SigningFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SigningFile {
    #[serde(default)]
    sign: Vec<String>,
    required: Option<bool>,
}

impl SigningFile {
    fn signs(&self, publication: &str) -> Option<bool> {
        self.sign
            .iter()
            .any(|name| name == publication)
            .then(|| self.required.unwrap_or(true))
    }
}

impl PublishingFile {
    pub fn signed(self, signing: SigningFile) -> Self {
        Self {
            signing: Some(signing),
            ..self
        }
    }

    pub(super) fn developed(mut self) -> Result<Self, LoadError> {
        match self.publications.get_mut(PLUGIN_MAVEN_PUBLICATION) {
            Some(plugin) if plugin.kind() == PublicationKind::Ivy => {
                return Err(DevelopmentError::PluginPublicationType.into());
            }
            Some(plugin) => plugin.java(),
            None => {
                let mut plugin = PublicationFile::default();
                plugin.java();
                self.publications.insert(PLUGIN_MAVEN_PUBLICATION.to_owned(), plugin);
            }
        }
        Ok(self)
    }

    pub(super) fn mark(
        &mut self,
        (name, id): (&str, &str),
        (display_name, description): (Option<String>, Option<String>),
    ) -> Result<(), LoadError> {
        match self.publications.entry(format!("{name}{PLUGIN_MARKER_MAVEN}")) {
            Entry::Occupied(slot) => Err(DevelopmentError::DuplicatePublication(slot.remove_entry().0).into()),
            Entry::Vacant(slot) => {
                slot.insert(PublicationFile {
                    group_id: Some(id.to_owned()),
                    artifact_id: Some(format!("{id}{PLUGIN_MARKER_SUFFIX}")),
                    marker: Some(MarkerFile {
                        display_name,
                        description,
                    }),
                    ..PublicationFile::default()
                });
                Ok(())
            }
        }
    }
}

#[derive(Debug)]
struct MarkerFile {
    display_name: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PublicationFile {
    #[serde(rename = "type")]
    kind: Option<PublicationKind>,
    from: Option<Component>,
    group_id: Option<String>,
    artifact_id: Option<String>,
    version: Option<String>,
    organisation: Option<String>,
    module: Option<String>,
    revision: Option<String>,
    #[serde(skip)]
    marker: Option<MarkerFile>,
}

type Overrides = (Option<String>, Option<String>, Option<String>);

impl PublicationFile {
    fn java(&mut self) {
        self.from.get_or_insert(Component::Java);
    }

    fn marker(&mut self, plugin: Option<PublicationId>) -> Option<Marker> {
        let (
            MarkerFile {
                display_name,
                description,
            },
            plugin,
        ) = self.marker.take().zip(plugin)?;
        Some(Marker::new(plugin, display_name, description))
    }

    fn kind(&self) -> PublicationKind {
        self.kind.unwrap_or(PublicationKind::Maven)
    }

    fn into_parts(self) -> Result<(PublicationKind, Option<Component>, Overrides), LoadError> {
        let Self {
            kind,
            from,
            group_id,
            artifact_id,
            version,
            organisation,
            module,
            revision,
            marker: _,
        } = self;
        let kind = kind.unwrap_or(PublicationKind::Maven);
        let ((owner, _), (_, stray), own, others) = match kind {
            PublicationKind::Maven => (
                MAVEN_PUBLICATION,
                IVY_PUBLICATION,
                (group_id, artifact_id, version),
                [organisation, module, revision],
            ),
            PublicationKind::Ivy => (
                IVY_PUBLICATION,
                MAVEN_PUBLICATION,
                (organisation, module, revision),
                [group_id, artifact_id, version],
            ),
        };
        others
            .iter()
            .position(Option::is_some)
            .map_or(Ok((kind, from, own)), |index| {
                Err(LoadErrorKind::UnknownObjectProperty(SET, stray[index], owner).into())
            })
    }
}

fn identity(
    (properties, (implicit, name)): (&Properties, &(String, String)),
    project: ProjectId,
    (group, artifact, version): Overrides,
) -> Identity {
    let property = |key| properties.get(Scope::Project(project), key);
    Identity::new(
        group.unwrap_or_else(|| property(GROUP).unwrap_or(implicit.as_str()).to_owned()),
        artifact.unwrap_or_else(|| name.as_str().to_owned()),
        version.unwrap_or_else(|| property(VERSION).unwrap_or(DEFAULT_VERSION).to_owned()),
    )
}

pub fn publications(
    projects: &Projects,
    (plugins, files, properties, modules): Publishing<'_>,
) -> Result<Publications, LoadError> {
    let (mut publications, mut repositories) = (TiVec::new(), TiVec::new());
    files.into_iter_enumerated().try_for_each(|(project, file)| {
        let Some(PublishingFile {
            publications: declared,
            repositories: targets,
            signing,
        }) = file
        else {
            return Ok(());
        };
        let signed = signing.iter().flat_map(|signing| &signing.sign);
        if let Some(unknown) = signed.into_iter().find(|name| !declared.contains_key(*name)) {
            return Err(LoadErrorKind::UnknownPublication(unknown.to_owned()).into());
        }
        let applies = |convention| plugins[project].iter().any(|plugin| plugin.applies(convention));
        let typed = |kind| applies(Convention::publications(kind));
        let plugin = declared
            .keys()
            .position(|name| name == PLUGIN_MAVEN_PUBLICATION)
            .map(|index| PublicationId::from(publications.len() + index));
        declared.into_iter().try_for_each(|(name, mut file)| {
            let kind = file.kind();
            if !typed(kind) {
                let known = PUBLICATION_TYPES[usize::from(typed(PublicationKind::Ivy))]
                    [usize::from(typed(PublicationKind::Maven))];
                return Err(LoadError::from(LoadErrorKind::PublicationType(kind.into(), known)));
            }
            let marker = file.marker(plugin);
            let (kind, from, overrides) = file.into_parts()?;
            if from.is_some() && !applies(Convention::JavaComponent) {
                return Err(LoadErrorKind::UnknownObjectProperty(GET, JAVA_COMPONENT, COMPONENT_CONTAINER).into());
            }
            if !is_identifier(&name) {
                return Err(LoadError::from(LoadErrorKind::PublicationName(name)));
            }
            let identity = identity((properties, &modules[project]), project, overrides);
            let signed = signing.as_ref().and_then(|signing| signing.signs(&name));
            publications.push(Publication::new(
                (project, name, kind),
                (from, signed, marker),
                identity,
            ));
            Ok(())
        })?;
        let mut names = Vec::new();
        let located: Vec<Repository> = targets
            .iter()
            .map(|target| target.located(projects.dir(project), &mut names).0)
            .collect();
        names.into_iter().zip(located).try_for_each(|(name, repository)| {
            if !is_identifier(&name) {
                return Err(LoadError::from(LoadErrorKind::RepositoryName(name)));
            }
            let root = match repository {
                Repository::Maven(dir) => RepositoryRoot::Directory(dir),
                Repository::MavenLocal => RepositoryRoot::MavenLocal,
                Repository::Ivy(ivy) if matches!(ivy.root, IvyRoot::Path(_)) => RepositoryRoot::Ivy(ivy),
                Repository::Remote(..) if typed(PublicationKind::Maven) => {
                    return Err(LoadErrorKind::RemoteRepository(name).into());
                }
                Repository::Ivy(_) if typed(PublicationKind::Ivy) => {
                    return Err(LoadErrorKind::RemoteRepository(name).into());
                }
                Repository::Remote(..) | Repository::Ivy(_) | Repository::FlatDir(_) => return Ok(()),
            };
            repositories.push(PublishingRepository::new(project, name, root));
            Ok(())
        })
    })?;
    let implicit = modules
        .iter_enumerated()
        .map(|(project, module)| identity((properties, module), project, (None, None, None)))
        .collect();
    Ok(Publications::new(publications, repositories, implicit))
}
