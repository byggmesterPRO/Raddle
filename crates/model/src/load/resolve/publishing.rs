use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry},
};

use enum_map::EnumMap;
use raddle_text::capitalized;
use typed_index_collections::TiSlice;

use super::{
    Action, Configurations, Convention, Draft, FilePattern, Implementation, LoadError, LoadErrorKind, Plugin,
    ProjectId, PublicationId, PublicationKind, Publications, Publish, PublishingAction, Relation, Relations,
    RepositoryId, Slot, TaskId, TaskSpec,
    config::{
        IVY_FILE, MODULE_FILE, POM_FILE, PUBLICATIONS_DIRECTORY, PUBLISH_GROUP, PUBLISH_LOCAL_TASK, PUBLISH_TASK,
    },
};

pub fn declare(
    declared: &mut BTreeMap<Cow<'static, str>, Slot>,
    (publications, project): (&Publications, ProjectId),
    plugins: &[Plugin],
) -> Result<(), LoadError> {
    let applies = |convention| plugins.iter().any(|plugin| plugin.applies(convention));
    let typed = move |kind| applies(Convention::publications(kind));
    PublishingTask::of(publications, project, (applies(Convention::Publishing), typed)).try_for_each(|kind| {
        match declared.entry(kind.name(publications)) {
            Entry::Occupied(slot) => Err(LoadError::from(LoadErrorKind::DuplicateTask(slot.remove_entry().0))),
            Entry::Vacant(slot) => {
                slot.insert((Draft::Publishing(kind), None));
                Ok(())
            }
        }
    })
}

pub fn declared(drafts: &TiSlice<TaskId, Draft>) -> Vec<(PublishingTask, TaskId)> {
    let mut declared = drafts
        .iter_enumerated()
        .filter_map(|(task, draft)| match draft {
            Draft::Publishing(kind) => Some((*kind, task)),
            Draft::File | Draft::Builtin(_) | Draft::Rule(_) => None,
        })
        .collect::<Vec<_>>();
    declared.sort_unstable();
    declared
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PublishingTask {
    Lifecycle(ProjectId),
    LocalLifecycle(ProjectId),
    Descriptor(PublicationId),
    Metadata(PublicationId),
    Local(PublicationId),
    Remote(PublicationId, RepositoryId),
    Repository(RepositoryId),
    Sign(PublicationId),
}

impl PublishingTask {
    pub fn of(
        publications: &Publications,
        project: ProjectId,
        (publishing, typed): (bool, impl Fn(PublicationKind) -> bool + Copy),
    ) -> impl Iterator<Item = Self> {
        let lifecycle = [
            publishing.then_some(Self::Lifecycle(project)),
            typed(PublicationKind::Maven).then_some(Self::LocalLifecycle(project)),
        ];
        let repositories = publications
            .repositories_of(project)
            .filter(move |&repository| typed(publications.repository(repository).kind()))
            .map(Self::Repository);
        lifecycle
            .into_iter()
            .flatten()
            .chain(repositories)
            .chain(publications.of(project).flat_map(move |publication| {
                let kind = publications.get(publication).kind();
                [
                    Some(Self::Descriptor(publication)),
                    Some(Self::Metadata(publication)),
                    (kind == PublicationKind::Maven).then_some(Self::Local(publication)),
                    publications.get(publication).signing().map(|_| Self::Sign(publication)),
                ]
                .into_iter()
                .flatten()
                .chain(
                    publications
                        .repositories_of(project)
                        .filter(move |&repository| publications.repository(repository).kind() == kind)
                        .map(move |repository| Self::Remote(publication, repository)),
                )
            }))
    }

    pub fn name(self, publications: &Publications) -> Cow<'static, str> {
        let publication = |id| capitalized(publications.get(id).name());
        let repository = |id| capitalized(publications.repository(id).name());
        match self {
            Self::Lifecycle(_) => Cow::Borrowed(PUBLISH_TASK),
            Self::LocalLifecycle(_) => Cow::Borrowed(PUBLISH_LOCAL_TASK),
            Self::Descriptor(id) => Cow::Owned(match publications.get(id).kind() {
                PublicationKind::Maven => format!("generatePomFileFor{}Publication", publication(id)),
                PublicationKind::Ivy => format!("generateDescriptorFileFor{}Publication", publication(id)),
            }),
            Self::Metadata(id) => Cow::Owned(format!("generateMetadataFileFor{}Publication", publication(id))),
            Self::Local(id) => Cow::Owned(format!("publish{}PublicationToMavenLocal", publication(id))),
            Self::Remote(id, target) => Cow::Owned(format!(
                "publish{}PublicationTo{}Repository",
                publication(id),
                repository(target)
            )),
            Self::Repository(target) => Cow::Owned(format!("publishAllPublicationsTo{}Repository", repository(target))),
            Self::Sign(id) => Cow::Owned(format!("sign{}Publication", publication(id))),
        }
    }

    fn description(self, publications: &Publications) -> Cow<'static, str> {
        let publication = |id| publications.get(id).name();
        let repository = |id| publications.repository(id).name();
        match self {
            Self::Lifecycle(_) => Cow::Borrowed("Publishes all publications produced by this project."),
            Self::LocalLifecycle(_) => {
                Cow::Borrowed("Publishes all Maven publications produced by this project to the local Maven cache.")
            }
            Self::Descriptor(id) => Cow::Owned(match publications.get(id).kind() {
                PublicationKind::Maven => {
                    format!("Generates the Maven POM file for publication '{}'.", publication(id))
                }
                PublicationKind::Ivy => format!(
                    "Generates the Ivy Module Descriptor XML file for publication '{}'.",
                    publication(id)
                ),
            }),
            Self::Metadata(id) => Cow::Owned(format!(
                "Generates the Gradle metadata file for publication '{}'.",
                publication(id)
            )),
            Self::Local(id) => Cow::Owned(format!(
                "Publishes Maven publication '{}' to the local Maven repository.",
                publication(id)
            )),
            Self::Remote(id, target) => Cow::Owned(format!(
                "Publishes {kind} publication '{}' to {kind} repository '{}'.",
                publication(id),
                repository(target),
                kind = publications.get(id).kind()
            )),
            Self::Repository(target) => Cow::Owned(format!(
                "Publishes all {} publications produced by this project to the {} repository.",
                publications.repository(target).kind(),
                repository(target)
            )),
            Self::Sign(id) => Cow::Owned(format!("Signs all artifacts in the '{}' publication.", publication(id))),
        }
    }

    fn publish(
        publication: PublicationId,
        (publications, configurations): (&Publications, &Configurations),
        task: impl Fn(Self) -> Option<TaskId>,
    ) -> (Publish, Vec<TaskId>) {
        let generator = |kind: Self| task(kind).expect("publication tasks are declared together");
        let published = publications
            .get(publication)
            .component()
            .map(|_| generator(Self::Metadata(publication)));
        let publish = Publish {
            publication,
            descriptor: generator(Self::Descriptor(publication)),
            metadata: published.filter(|_| publications.publishes_metadata(publication)),
        };
        let generators = [Some(publish.descriptor), published].into_iter().flatten();
        let generators = generators.chain(task(Self::Sign(publication)));
        let depends_on = generators.chain(artifacts((publications, configurations), publication));
        (publish, depends_on.collect())
    }

    pub fn spec(
        self,
        publications: &Publications,
        configurations: &Configurations,
        declared: &[(Self, TaskId)],
    ) -> (TaskSpec, Relations) {
        let task = |kind: Self| {
            declared
                .binary_search_by_key(&kind, |&(known, _)| known)
                .ok()
                .map(|index| declared[index].1)
        };
        let publish = |publication| Self::publish(publication, (publications, configurations), task);
        let (action, enabled, depends_on) = match self {
            Self::Lifecycle(project) => (
                None,
                true,
                publications
                    .of(project)
                    .flat_map(move |publication| {
                        publications
                            .repositories_of(project)
                            .map(move |repository| Self::Remote(publication, repository))
                    })
                    .filter_map(&task)
                    .collect(),
            ),
            Self::LocalLifecycle(project) => (
                None,
                true,
                publications.of(project).map(Self::Local).filter_map(&task).collect(),
            ),
            Self::Repository(target) => (
                None,
                true,
                publications
                    .of(publications.repository(target).project())
                    .map(|publication| Self::Remote(publication, target))
                    .filter_map(&task)
                    .collect(),
            ),
            Self::Descriptor(id) => (
                Some(match publications.get(id).kind() {
                    PublicationKind::Maven => PublishingAction::GenerateMavenPom(id, file(publications, id, POM_FILE)),
                    PublicationKind::Ivy => {
                        PublishingAction::GenerateIvyDescriptor(id, file(publications, id, IVY_FILE))
                    }
                }),
                true,
                Vec::new(),
            ),
            Self::Metadata(publication) => (
                Some(PublishingAction::GenerateModuleMetadata(
                    publication,
                    file(publications, publication, MODULE_FILE),
                )),
                publications.publishes_metadata(publication),
                artifacts((publications, configurations), publication).collect(),
            ),
            Self::Local(publication) => {
                let (publish, depends_on) = publish(publication);
                (Some(PublishingAction::PublishToMavenLocal(publish)), true, depends_on)
            }
            Self::Sign(publication) => {
                let (publish, mut depends_on) = publish(publication);
                depends_on.retain(|&dependency| Some(dependency) != task(self));
                (Some(PublishingAction::Sign(publish)), true, depends_on)
            }
            Self::Remote(publication, target) => {
                let (publish, depends_on) = publish(publication);
                let action = match publications.repository(target).kind() {
                    PublicationKind::Maven => PublishingAction::PublishToMavenRepository(publish, target),
                    PublicationKind::Ivy => PublishingAction::PublishToIvyRepository(publish, target),
                };
                (Some(action), true, depends_on)
            }
        };
        let group = (!matches!(self, Self::Sign(_))).then_some(Cow::Borrowed(PUBLISH_GROUP));
        let spec = TaskSpec::generated(
            (Some(self.description(publications)), group),
            action.map(|action| Implementation::Action(Action::Publishing(action))),
            enabled,
        );
        let mut relations = EnumMap::default();
        relations[Relation::DependsOn] = depends_on;
        (spec, relations)
    }
}

fn file(publications: &Publications, id: PublicationId, name: &str) -> FilePattern {
    FilePattern::path(format!(
        "{PUBLICATIONS_DIRECTORY}/{}/{name}",
        publications.get(id).name()
    ))
}

fn artifacts<'a>(
    (publications, configurations): (&'a Publications, &'a Configurations),
    id: PublicationId,
) -> impl Iterator<Item = TaskId> + 'a {
    let publication = publications.get(id);
    publication
        .component()
        .into_iter()
        .flat_map(move |component| component.variants(configurations, publication.project()))
        .flat_map(move |variant| configurations.artifacts(variant))
}
