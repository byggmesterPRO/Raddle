use std::iter;

use raddle_rows::Rows;
use typed_index_collections::TiVec;

use super::{
    ConfigurationId, Content, Exclusive, PluginRequest, ProjectId, Repository, Resolution, Scripts,
    config::{CORE_APPLY, CORE_ARTIFACT, CORE_VERSION},
};

pub type Resolving<'a> = (&'a [Repository], &'a [String], Option<(&'a [Content], &'a [Exclusive])>);

type Requested = (String, (Option<String>, Option<String>, Option<String>), (bool, bool, Option<&'static str>));

pub(crate) type Declared = (
    Vec<Vec<(Repository, Content)>>,
    Vec<Vec<String>>,
    Vec<usize>,
    Vec<Vec<(Requested, bool)>>,
    TiVec<ProjectId, Option<ProjectId>>,
    Vec<Exclusive>,
);

fn request(
    (id, (original, version, artifact), (apply, core, problem)): Requested,
    marker: Option<ConfigurationId>,
) -> PluginRequest {
    let resolution = match (problem, core, (&version, &artifact, apply)) {
        (Some(problem), _, _) => Resolution::Module(problem),
        (None, true, (Some(_), _, _)) => Resolution::Clarified(CORE_VERSION),
        (None, true, (None, Some(_), _)) => Resolution::Clarified(CORE_ARTIFACT),
        (None, true, (None, None, false)) => Resolution::Clarified(CORE_APPLY),
        (None, true, (None, None, true)) => Resolution::Core,
        (None, false, _) if marker.is_some() => Resolution::Marker,
        (None, false, _) => Resolution::Unversioned,
    };
    PluginRequest {
        id,
        version,
        original,
        artifact,
        apply,
        resolution,
        marker,
    }
}

pub(crate) fn declare(
    (located, names, counts, requests, parents, exclusive): Declared,
    classpath: impl Fn(ProjectId) -> ConfigurationId,
) -> (Scripts, Vec<(ConfigurationId, ConfigurationId)>) {
    let mut requests = requests
        .into_iter()
        .enumerate()
        .map(|(index, requested)| {
            let mut markers = (usize::from(classpath(ProjectId::from(index))) + 1..).map(ConfigurationId::from);
            requested
                .into_iter()
                .map(|(requested, marker)| request(requested, marker.then(|| markers.next()).flatten()))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    (0..requests.len()).for_each(|index| {
        let (declared, rest) = requests.split_at_mut(index);
        rest[0].iter_mut().for_each(|request| {
            let ancestor = iter::successors(parents[ProjectId::from(index)], |&parent| parents[parent]).find_map(
                |ancestor| {
                    declared
                        .get(usize::from(ancestor))?
                        .iter()
                        .find(|known| known.provides(request))
                },
            );
            request.on_classpath(ancestor);
        });
    });
    let edges = requests
        .iter()
        .enumerate()
        .flat_map(|(index, requested)| {
            let owner = classpath(ProjectId::from(index));
            requested
                .iter()
                .filter(|request| request.is_marker())
                .filter_map(move |request| Some((owner, request.marker?)))
        })
        .collect();
    let (repositories, contents): (Vec<Vec<_>>, Vec<Vec<_>>) = located
        .into_iter()
        .map(|located| located.into_iter().unzip())
        .unzip();
    let scripts = Scripts {
        repositories: repositories.into_iter().collect::<Rows<_, _>>(),
        names: names.into_iter().collect(),
        contents: contents.into_iter().collect(),
        plugins: TiVec::from(counts),
        requests: requests.into_iter().collect(),
        exclusive,
    };
    (scripts, edges)
}
