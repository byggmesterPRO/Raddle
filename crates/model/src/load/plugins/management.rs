use std::{mem, path::Path as FsPath};

use miette::SourceSpan;
use serde::Deserialize;
use toml::Spanned;

use super::{
    Exclusive, ExclusiveFile, PluginError, ReferenceError, Rejected, RepositoryFile,
    config::{MODULE_EMPTY, MODULE_FORMAT, MODULE_SEPARATOR},
    validated,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct PluginManagementFile {
    #[serde(default)]
    repositories: Vec<RepositoryFile>,
    #[serde(default)]
    exclusive_content: Vec<ExclusiveFile>,
    #[serde(skip)]
    exclusive: Vec<Exclusive>,
    #[serde(default)]
    plugins: Vec<Spanned<DefaultVersionFile>>,
    #[serde(default)]
    resolution_strategy: ResolutionStrategyFile,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultVersionFile {
    id: String,
    version: Option<String>,
    apply: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct ResolutionStrategyFile {
    #[serde(default)]
    each_plugin: Vec<EachPluginFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct EachPluginFile {
    id: String,
    use_version: Option<String>,
    use_module: Option<String>,
}

impl PluginManagementFile {
    pub fn checked(mut self, root: &FsPath) -> Result<Self, (Rejected, SourceSpan)> {
        self.plugins.iter().enumerate().try_for_each(|(index, spec)| {
            let DefaultVersionFile { id, version, apply } = spec.get_ref();
            let failed = |error| (Rejected::Plugin(error), SourceSpan::from(spec.span()));
            validated(id).map_err(failed)?;
            let conflicting = version.as_ref().is_some_and(|version| {
                self.plugins[..index].iter().map(Spanned::get_ref).any(|earlier| {
                    earlier.id == *id && earlier.version.as_ref().is_some_and(|earlier| earlier != version)
                })
            });
            match (conflicting, apply) {
                (true, _) => Err(failed(PluginError::DefaultVersion)),
                (false, Some(true)) => Err(failed(PluginError::ManagementApply)),
                (false, _) => Ok(()),
            }
        })?;
        let mut names = Vec::new();
        self.repositories.iter().for_each(|repository| {
            repository.located(root, &mut names);
        });
        self.exclusive = mem::take(&mut self.exclusive_content)
            .into_iter()
            .map(|file| file.resolved(&names))
            .collect::<Result<_, _>>()
            .map_err(|name| {
                let span = name.span().into();
                (Rejected::Reference(ReferenceError::Repository(name.into_inner())), span)
            })?;
        Ok(self)
    }

    pub fn target<'m>(
        &'m self,
        id: &str,
        version: Option<&'m str>,
    ) -> (Option<&'m str>, Option<&'m str>, Option<&'static str>) {
        let version = version.or_else(|| {
            self.plugins
                .iter()
                .map(Spanned::get_ref)
                .find(|default| default.id == id)
                .and_then(|default| default.version.as_deref())
        });
        self.resolution_strategy
            .each_plugin
            .iter()
            .filter(|rule| rule.id == id)
            .fold((version, None, None), |(version, artifact, problem), rule| {
                let module = rule.use_module.as_deref().map(|notation| {
                    let problem = invalid(notation);
                    let notation = notation
                        .match_indices(MODULE_SEPARATOR)
                        .nth(2)
                        .filter(|_| problem.is_none())
                        .map_or(notation, |(end, _)| &notation[..end]);
                    (notation, problem)
                });
                (
                    rule.use_version.as_deref().or(version),
                    module.map(|(notation, _)| notation).or(artifact),
                    problem.or_else(|| module.and_then(|(_, problem)| problem)),
                )
            })
    }

    pub fn into_repositories(mut self) -> (Vec<RepositoryFile>, Vec<Exclusive>) {
        if self.repositories.is_empty() {
            self.repositories.push(RepositoryFile::GradlePluginPortal);
        }
        (self.repositories, self.exclusive)
    }
}

fn invalid(notation: &str) -> Option<&'static str> {
    let mut parts = notation.split(MODULE_SEPARATOR);
    let (group, version) = (parts.next(), parts.nth(1));
    if (1..=3).contains(&notation.matches(MODULE_SEPARATOR).count()) {
        (group.is_none_or(str::is_empty) || version.is_none_or(str::is_empty)).then_some(MODULE_EMPTY)
    } else {
        Some(MODULE_FORMAT)
    }
}
