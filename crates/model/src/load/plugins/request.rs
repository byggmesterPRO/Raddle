use miette::SourceSpan;
use toml::Spanned;

use super::{
    BuildscriptFile, Catalog, DependencyNotation, ModuleDependency, Plugin, PluginError, PluginManagementFile,
    PluginRequest, PluginSpec, ReferenceError, Rejected, ScriptFile, applying,
    config::{CORE_APPLY, CORE_ARTIFACT, CORE_VERSION},
    core,
};

type Failure = (Rejected, SourceSpan);

enum Resolved {
    Core(Plugin),
    External(PluginRequest, DependencyNotation),
}

pub fn requests(
    specs: Vec<Spanned<PluginSpec>>,
    buildscript: BuildscriptFile,
    (catalog, management): (&Catalog, &PluginManagementFile),
    (applied, text): (Vec<Plugin>, &str),
) -> Result<(Vec<Plugin>, ScriptFile), Failure> {
    duplicates(&specs, catalog, text)?;
    let requested = !specs.is_empty();
    specs
        .into_iter()
        .try_fold((applied, Vec::new()), |(applied, mut requests), spec| {
            let span = SourceSpan::from(spec.span());
            match resolved(spec.into_inner(), (catalog, management)) {
                Ok(Resolved::Core(plugin)) => Ok((applying(applied, plugin), requests)),
                Ok(Resolved::External(request, marker)) => {
                    requests.push((request, marker));
                    Ok((applied, requests))
                }
                Err(rejected) => Err((rejected, span)),
            }
        })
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

fn resolved(spec: PluginSpec, (catalog, management): (&Catalog, &PluginManagementFile)) -> Result<Resolved, Rejected> {
    let (id, version, apply) = spec.requested(catalog)?;
    if id.is_empty() {
        return Err(Rejected::Plugin(PluginError::EmptyId));
    }
    if version.as_deref().is_some_and(str::is_empty) {
        return Err(Rejected::Plugin(PluginError::EmptyVersion));
    }
    let (version, artifact) = management.target(&id, version);
    if let Some(plugin) = core(&id) {
        let clarification = match (&version, &artifact, apply) {
            (Some(_), _, _) => CORE_VERSION,
            (None, Some(_), _) => CORE_ARTIFACT,
            (None, None, false) => CORE_APPLY,
            (None, None, true) => return Ok(Resolved::Core(plugin)),
        };
        return Err(Rejected::Plugin(PluginError::Core(id, clarification)));
    }
    let request = PluginRequest::new(id, (version, artifact), apply);
    let Some(marker) = request.marker().map(|marker| marker.to_string()) else {
        return Err(Rejected::Plugin(request.not_found(&[])));
    };
    marker
        .parse::<ModuleDependency>()
        .map(|marker| Resolved::External(request, DependencyNotation::Module(marker)))
        .map_err(|error| Rejected::Reference(ReferenceError::Notation(error)))
}

fn duplicates(specs: &[Spanned<PluginSpec>], catalog: &Catalog, text: &str) -> Result<(), Failure> {
    specs.iter().enumerate().try_for_each(|(index, spec)| {
        let Some(id) = spec.get_ref().id(catalog) else {
            return Ok(());
        };
        specs[..index]
            .iter()
            .find(|earlier| earlier.get_ref().id(catalog) == Some(id))
            .map_or(Ok(()), |first| {
                let line = text[..first.span().start].matches('\n').count() + 1;
                let duplicate = PluginError::Duplicate(id.to_owned(), line);
                Err((Rejected::Plugin(duplicate), spec.span().into()))
            })
    })
}
