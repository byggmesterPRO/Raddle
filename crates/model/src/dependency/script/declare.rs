use std::iter;

use raddle_rows::Rows;
use typed_index_collections::TiVec;

use super::{
    Content, Exclusive, PluginRequest, ProjectId, Repository, Resolution, Scripts,
    config::{CORE_APPLY, CORE_ARTIFACT, CORE_VERSION},
};

pub type Resolving<'a> = (&'a [Repository], &'a [String], Option<(&'a [Content], &'a [Exclusive])>);

pub type Located = (Rows<ProjectId, Repository>, Rows<ProjectId, String>, Rows<ProjectId, Content>);

pub(crate) fn request(
    id: String,
    (original, version, artifact): (Option<String>, Option<String>, Option<String>),
    (apply, core, problem): (bool, bool, Option<&'static str>),
) -> PluginRequest {
    let resolution = match (problem, core, (&version, &artifact, apply)) {
        (Some(problem), _, _) => Resolution::Module(problem),
        (None, true, (Some(_), _, _)) => Resolution::Clarified(CORE_VERSION),
        (None, true, (None, Some(_), _)) => Resolution::Clarified(CORE_ARTIFACT),
        (None, true, (None, None, false)) => Resolution::Clarified(CORE_APPLY),
        (None, true, (None, None, true)) => Resolution::Core,
        (None, false, (None, None, _)) => Resolution::Unversioned,
        (None, false, _) => Resolution::Marker,
    };
    PluginRequest {
        id,
        version,
        original,
        artifact,
        apply,
        resolution,
    }
}

pub(crate) fn scripts(
    (repositories, names, contents): Located,
    plugins: TiVec<ProjectId, usize>,
    (mut requests, parents): (Vec<Vec<PluginRequest>>, TiVec<ProjectId, Option<ProjectId>>),
    exclusive: Vec<Exclusive>,
) -> (Scripts, Vec<bool>) {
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
    let markers = requests.iter().flatten().map(PluginRequest::is_marker).collect();
    let scripts = Scripts {
        repositories,
        names,
        contents,
        plugins,
        requests: requests.into_iter().collect(),
        exclusive,
    };
    (scripts, markers)
}
