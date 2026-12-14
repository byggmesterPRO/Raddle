use super::{DependencyNotation, Deserialize, PluginRequest, RepositoryFile};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildscriptFile {
    #[serde(default)]
    pub repositories: Vec<RepositoryFile>,
    #[serde(default)]
    pub dependencies: ClasspathFile,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClasspathFile {
    #[serde(default)]
    pub classpath: Vec<DependencyNotation>,
}

#[derive(Debug, Default)]
pub struct ScriptFile {
    pub buildscript: BuildscriptFile,
    pub requests: Vec<(PluginRequest, Option<DependencyNotation>)>,
    pub requested: bool,
}
