use miette::SourceSpan;
use serde::Deserialize;
use toml::Spanned;

use super::{
    PluginError, Rejected, RepositoryFile,
    config::{MODULE_EMPTY, MODULE_FORMAT, MODULE_SEPARATOR},
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct PluginManagementFile {
    #[serde(default)]
    pub repositories: Vec<RepositoryFile>,
    #[serde(default)]
    plugins: Vec<Spanned<DefaultVersionFile>>,
    #[serde(default)]
    resolution_strategy: ResolutionStrategyFile,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultVersionFile {
    id: String,
    version: String,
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
    use_module: Option<Spanned<String>>,
}

impl PluginManagementFile {
    pub fn checked(mut self) -> Result<Self, (Rejected, SourceSpan)> {
        self.plugins.iter().enumerate().try_for_each(|(index, spec)| {
            let DefaultVersionFile { id, version, apply } = spec.get_ref();
            let conflicting = self.plugins[..index]
                .iter()
                .any(|earlier| earlier.get_ref().id == *id && earlier.get_ref().version != *version);
            match (apply, conflicting) {
                (Some(true), _) => Err((Rejected::Plugin(PluginError::ManagementApply), spec.span().into())),
                (_, true) => Err((Rejected::Plugin(PluginError::DefaultVersion), spec.span().into())),
                (_, false) => Ok(()),
            }
        })?;
        self.resolution_strategy
            .each_plugin
            .iter()
            .filter_map(|rule| rule.use_module.as_ref())
            .try_for_each(|module| {
                let notation = module.get_ref();
                let mut parts = notation.split(MODULE_SEPARATOR);
                let (group, version) = (parts.next(), parts.nth(1));
                let problem = if !(1..=3).contains(&notation.matches(MODULE_SEPARATOR).count()) {
                    Some(MODULE_FORMAT)
                } else {
                    (group.is_none_or(str::is_empty) || version.is_none_or(str::is_empty)).then_some(MODULE_EMPTY)
                };
                problem.map_or(Ok(()), |problem| {
                    let error = PluginError::Module(notation.as_str().to_owned(), problem);
                    Err((Rejected::Plugin(error), module.span().into()))
                })
            })?;
        if self.repositories.is_empty() {
            self.repositories.push(RepositoryFile::GradlePluginPortal);
        }
        Ok(self)
    }

    pub fn target(&self, id: &str, version: Option<String>) -> (Option<String>, Option<String>) {
        let version = version.or_else(|| {
            self.plugins
                .iter()
                .map(Spanned::get_ref)
                .find(|default| default.id == id)
                .map(|default| default.version.as_str().to_owned())
        });
        self.resolution_strategy
            .each_plugin
            .iter()
            .filter(|rule| rule.id == id)
            .fold((version, None), |(version, artifact), rule| {
                let module = rule.use_module.as_ref().map(|module| {
                    let notation = module.get_ref().as_str();
                    notation
                        .match_indices(MODULE_SEPARATOR)
                        .nth(2)
                        .map_or(notation, |(end, _)| &notation[..end])
                        .to_owned()
                });
                (rule.use_version.as_deref().map(str::to_owned).or(version), module.or(artifact))
            })
    }
}
