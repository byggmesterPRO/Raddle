use typed_index_collections::TiSlice;

use super::{
    BaseFile, Compatibility, ConfigurationId, Configurations, JavaFile, Path, ProjectId, Projects, Properties,
    Publications, ReferenceError, Scope, TaskId,
    config::{DEFAULT_VERSION, INSTALL_TASK, START_SCRIPTS_TASK, VERSION},
    file::{Reference, Resolve, Unresolved},
    located_reference, task,
};

pub struct Context<'a> {
    pub projects: &'a Projects,
    pub properties: &'a Properties,
    pub publications: &'a Publications,
    pub project: &'a TiSlice<TaskId, ProjectId>,
    pub path: &'a TiSlice<TaskId, Path>,
    pub configurations: &'a Configurations,
    pub owner: ProjectId,
    pub task: TaskId,
    pub archives: Option<&'a (BaseFile, Option<JavaFile>)>,
    pub application: bool,
}

impl Context<'_> {
    fn version(&self) -> Option<&str> {
        self.properties
            .get(Scope::Project(self.owner), VERSION)
            .filter(|&version| version != DEFAULT_VERSION)
    }
}

impl Resolve for Context<'_> {
    fn task(&self, reference: &Reference) -> Result<TaskId, Unresolved> {
        located_reference(
            reference,
            task(self.projects, self.project, self.path, self.owner, reference.get_ref()),
        )
    }

    fn archive(&self, base_name: Option<&str>, file: (&str, Option<&str>)) -> Option<String> {
        let (base, java) = self.archives?;
        let name = (
            self.publications.implicit(self.owner).artifact,
            base_name,
            self.version(),
        );
        Some(base.archive(name, file, java.is_some()))
    }

    fn compatibility(&self) -> Compatibility {
        self.archives
            .and_then(|(_, java)| java.as_ref())
            .map_or_default(JavaFile::compatibility)
    }

    fn infers_module_path(&self) -> bool {
        self.archives
            .and_then(|(_, java)| java.as_ref())
            .is_none_or(JavaFile::infers_module_path)
    }

    fn api_title(&self) -> String {
        let name = self.publications.implicit(self.owner).artifact;
        self.version()
            .map_or_else(|| format!("{name} API"), |version| format!("{name} {version} API"))
    }

    fn installation(&self) -> Option<TaskId> {
        let installing = self.application && self.path[self.task].name() == Some(INSTALL_TASK);
        installing
            .then(|| task(self.projects, self.project, self.path, self.owner, START_SCRIPTS_TASK).ok())
            .flatten()
    }

    fn configuration(&self, reference: &Reference) -> Result<ConfigurationId, Unresolved> {
        let name = reference.get_ref();
        located_reference(
            reference,
            self.configurations
                .of(self.owner)
                .find(|&id| self.configurations[id].name() == name)
                .ok_or_else(|| ReferenceError::Configuration(name.to_owned())),
        )
    }
}
