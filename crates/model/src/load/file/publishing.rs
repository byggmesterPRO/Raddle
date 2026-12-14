use std::collections::BTreeMap;

use serde::Deserialize;
use typed_index_collections::{TiSlice, TiVec};

use super::{
    Component, Convention, Identity, IvyRoot, LoadError, LoadErrorKind, Plugin, ProjectId, Projects, Properties,
    Publication, PublicationKind, Publications, PublishingRepository, Repository, RepositoryFile, RepositoryRoot,
    Scope,
    config::{
        COMPONENT_CONTAINER, DEFAULT_VERSION, GET, GROUP, IVY_PUBLICATION, JAVA_COMPONENT, MAVEN_PUBLICATION,
        PUBLICATION_TYPES, SET, VERSION,
    },
    implicit_group, is_identifier,
};

pub type Publishing<'a> = (
    &'a TiSlice<ProjectId, Vec<Plugin>>,
    TiVec<ProjectId, Option<PublishingFile>>,
    &'a Properties,
);

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishingFile {
    #[serde(default)]
    publications: BTreeMap<String, PublicationFile>,
    #[serde(default)]
    repositories: Vec<RepositoryFile>,
}

#[derive(Debug, Deserialize)]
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
}

type Overrides = (Option<String>, Option<String>, Option<String>);

impl PublicationFile {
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
    (projects, properties): (&Projects, &Properties),
    project: ProjectId,
    (group, artifact, version): Overrides,
) -> Identity {
    let property = |name| properties.get(Scope::Project(project), name);
    let group = group.unwrap_or_else(|| {
        property(GROUP).map_or_else(
            || implicit_group(projects.path(project), projects.name(Projects::ROOT)).to_string(),
            str::to_owned,
        )
    });
    Identity::new(
        group,
        artifact.unwrap_or_else(|| projects.name(project).to_owned()),
        version.unwrap_or_else(|| property(VERSION).unwrap_or(DEFAULT_VERSION).to_owned()),
    )
}

pub fn publications(
    projects: &Projects,
    (plugins, files, properties): Publishing<'_>,
) -> Result<Publications, LoadError> {
    let (mut publications, mut repositories) = (TiVec::new(), TiVec::new());
    files.into_iter_enumerated().try_for_each(|(project, file)| {
        let Some(PublishingFile {
            publications: declared,
            repositories: targets,
        }) = file
        else {
            return Ok(());
        };
        let applies = |convention| plugins[project].iter().any(|plugin| plugin.applies(convention));
        let typed = |kind| applies(Convention::publications(kind));
        declared.into_iter().try_for_each(|(name, file)| {
            let kind = file.kind();
            if !typed(kind) {
                let known = PUBLICATION_TYPES[usize::from(typed(PublicationKind::Ivy))]
                    [usize::from(typed(PublicationKind::Maven))];
                return Err(LoadError::from(LoadErrorKind::PublicationType(kind.into(), known)));
            }
            let (kind, from, overrides) = file.into_parts()?;
            if from.is_some() && !applies(Convention::JavaComponent) {
                return Err(LoadErrorKind::UnknownObjectProperty(GET, JAVA_COMPONENT, COMPONENT_CONTAINER).into());
            }
            if !is_identifier(&name) {
                return Err(LoadError::from(LoadErrorKind::PublicationName(name)));
            }
            let identity = identity((projects, properties), project, overrides);
            publications.push(Publication::new((project, name, kind), from, identity));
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
    let implicit = projects
        .ids()
        .map(|project| identity((projects, properties), project, (None, None, None)))
        .collect();
    Ok(Publications::new(publications, repositories, implicit))
}
