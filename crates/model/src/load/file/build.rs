use super::{
    ApplicationFile, AttributesSchemaFile, BTreeMap, BaseFile, BuildscriptFile, ComponentFile, ConfigurationFile,
    ConfigurationNoun, DependencyNotation, Deserialize, ExclusiveFile, GradlePluginFile, IndexMap, JavaFile,
    JavaPlatformFile, LockingFile, ModuleFile, Name, PluginSpec, PublishingFile, RepositoryFile, SigningFile, Spanned,
    Task, TaskFile, TransformFile,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct BuildFile {
    #[serde(default)]
    pub plugins: Vec<Spanned<PluginSpec>>,
    #[serde(default)]
    pub buildscript: BuildscriptFile,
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
    pub java_platform: Option<Spanned<JavaPlatformFile>>,
    pub gradle_plugin: Option<Spanned<GradlePluginFile>>,
    pub publishing: Option<Spanned<PublishingFile>>,
    pub signing: Option<Spanned<SigningFile>>,
}
