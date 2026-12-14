use super::{DependencyNotation, Deserialize, RepositoryFile};

pub type Requested = (
    String,
    (Option<String>, Option<String>, Option<String>),
    (bool, bool, Option<&'static str>),
);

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
    pub requests: Vec<(Requested, Option<DependencyNotation>)>,
    pub requested: bool,
}
