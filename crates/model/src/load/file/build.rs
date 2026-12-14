use super::{
    ApplicationFile, AttributesSchemaFile, BTreeMap, BaseFile, ComponentFile, ConfigurationFile, ConfigurationNoun,
    Deserialize, DependencyNotation, ExclusiveFile, Include, IndexMap, JavaFile, LockingFile, ModuleFile, Name,
    PluginRequest, Project, PublishingFile, RepositoryFile, Spanned, Task, TaskFile, TransformFile,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsFile {
    pub name: Option<Name<Project>>,
    #[serde(default)]
    pub include: Vec<Include>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct BuildFile {
    #[serde(default)]
    pub plugins: Vec<Spanned<PluginRequest>>,
    pub group: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub default_tasks: Vec<String>,
    #[serde(default)]
    pub tasks: BTreeMap<Name<Task>, TaskFile>,
    #[serde(default)]
    pub repositories: Vec<RepositoryFile>,
    #[serde(default)]
    pub configurations: BTreeMap<Name<ConfigurationNoun>, ConfigurationFile>,
    #[serde(default)]
    pub dependencies: BTreeMap<Spanned<String>, Vec<DependencyNotation>>,
    #[serde(default)]
    pub constraints: BTreeMap<Spanned<String>, Vec<DependencyNotation>>,
    #[serde(default)]
    pub modules: IndexMap<Spanned<String>, ModuleFile>,
    #[serde(default)]
    pub components: IndexMap<Spanned<String>, ComponentFile>,
    #[serde(default)]
    pub dependency_locking: LockingFile,
    #[serde(default)]
    pub attributes_schema: AttributesSchemaFile,
    #[serde(default)]
    pub transforms: Vec<TransformFile>,
    #[serde(default)]
    pub exclusive_content: Vec<ExclusiveFile>,
    pub java: Option<Spanned<JavaFile>>,
    pub base: Option<Spanned<BaseFile>>,
    pub application: Option<Spanned<ApplicationFile>>,
    pub publishing: Option<Spanned<PublishingFile>>,
}
