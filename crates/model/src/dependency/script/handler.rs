use super::{ConfigurationId, Content, Exclusive, PluginError, ProjectId, Repository, Scripts};

pub type Resolving<'a> = (&'a [Repository], &'a [String], Option<(&'a [Content], &'a [Exclusive])>);

pub struct ScriptHandler<'a> {
    scripts: &'a Scripts,
    project: ProjectId,
    classpath: ConfigurationId,
}

impl<'a> ScriptHandler<'a> {
    pub(crate) const fn new(scripts: &'a Scripts, (project, classpath): (ProjectId, ConfigurationId)) -> Self {
        Self {
            scripts,
            project,
            classpath,
        }
    }

    #[must_use]
    pub const fn classpath(&self) -> ConfigurationId {
        self.classpath
    }

    pub fn configurations(&self) -> impl Iterator<Item = ConfigurationId> + use<'a> {
        let markers = self.scripts.requests.get(self.project).iter().filter(|request| request.is_marker());
        let first = usize::from(self.classpath);
        (first..=first + markers.count()).map(ConfigurationId::from)
    }

    pub fn resolve(&self, found: impl FnMut(ConfigurationId) -> bool) -> Result<(), PluginError> {
        self.scripts.resolve((self.project, self.classpath), found)
    }

    pub fn apply(&self) -> Result<(), PluginError> {
        self.scripts.apply(self.project)
    }
}
