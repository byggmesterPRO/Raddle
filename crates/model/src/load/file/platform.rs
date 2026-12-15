use super::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct JavaPlatformFile {
    #[serde(default)]
    allow_dependencies: bool,
}

impl JavaPlatformFile {
    pub const fn allows_dependencies(&self) -> bool {
        self.allow_dependencies
    }
}
