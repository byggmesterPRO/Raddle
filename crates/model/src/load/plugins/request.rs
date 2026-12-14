use miette::SourceSpan;
use toml::Spanned;

use super::{
    BuildscriptFile, Catalog, DependencyNotation, ModuleDependency, Plugin, PluginError, PluginManagementFile,
    PluginRequest, PluginSpec, ReferenceError, Rejected, Requested, Resolution, ScriptFile, applying,
    config::{CORE_APPLY, CORE_ARTIFACT, CORE_VERSION},
    core,
};

type Failure = (Rejected, SourceSpan);

type Declared = (Requested, SourceSpan, usize);

pub fn requests(
    specs: Vec<Spanned<PluginSpec>>,
    buildscript: BuildscriptFile,
    (catalog, management): (&Catalog, &PluginManagementFile),
    (applied, text): (Vec<Plugin>, &str),
) -> Result<(Vec<Plugin>, ScriptFile), Failure> {
    let declared = specs
        .into_iter()
        .map(|spec| {
            let (span, start) = (SourceSpan::from(spec.span()), spec.span().start);
            spec.into_inner()
                .requested(catalog)
                .map(|requested| (requested, span, start))
                .map_err(|rejected| (rejected, span))
        })
        .collect::<Result<Vec<Declared>, Failure>>()?;
    duplicates(&declared, text)?;
    let requested = !declared.is_empty();
    declared
        .into_iter()
        .try_fold(
            (applied, Vec::new()),
            |(applied, mut requests), ((id, version, apply), span, _)| {
                let (target, artifact, problem) = management.target(&id, version.as_deref());
                let (target, artifact) = (target.map(str::to_owned), artifact.map(str::to_owned));
                let plugin = core(&id);
                let resolution = match (problem, plugin, (&target, &artifact, apply)) {
                    (Some(problem), _, _) => Resolution::Module(problem),
                    (None, Some(_), (Some(_), _, _)) => Resolution::Clarified(CORE_VERSION),
                    (None, Some(_), (None, Some(_), _)) => Resolution::Clarified(CORE_ARTIFACT),
                    (None, Some(_), (None, None, false)) => Resolution::Clarified(CORE_APPLY),
                    (None, Some(_), (None, None, true)) => Resolution::Core,
                    (None, None, (None, None, _)) => Resolution::Unversioned,
                    (None, None, _) => Resolution::Marker,
                };
                let marker = marker(&id, (&target, &artifact)).filter(|_| resolution == Resolution::Marker);
                let marker = marker.transpose().map_err(|error| (Rejected::Reference(error), span))?;
                let request = PluginRequest::new(id, (version, target, artifact), (apply, resolution));
                requests.push((request, marker));
                let applied = match plugin {
                    Some(plugin) => applying(applied, plugin),
                    None => applied,
                };
                Ok((applied, requests))
            },
        )
        .map(|(applied, requests)| {
            (
                applied,
                ScriptFile {
                    buildscript,
                    requests,
                    requested,
                },
            )
        })
}

fn marker(
    id: &str,
    (version, artifact): (&Option<String>, &Option<String>),
) -> Option<Result<DependencyNotation, ReferenceError>> {
    let marker = match (artifact, version) {
        (Some(artifact), _) => artifact.parse::<ModuleDependency>().map_err(ReferenceError::Notation),
        (None, Some(version)) => ModuleDependency::marker(id, version).map_err(ReferenceError::Notation),
        (None, None) => return None,
    };
    Some(marker.map(DependencyNotation::Module))
}

fn duplicates(declared: &[Declared], text: &str) -> Result<(), Failure> {
    declared
        .iter()
        .enumerate()
        .try_for_each(|(index, ((id, _, _), span, _))| {
            declared[..index]
                .iter()
                .find(|((earlier, _, _), _, _)| earlier == id)
                .map_or(Ok(()), |(_, _, start)| {
                    let line = text[..*start].matches('\n').count() + 1;
                    Err((
                        Rejected::Plugin(PluginError::Duplicate(id.as_str().to_owned(), line)),
                        *span,
                    ))
                })
        })
}
