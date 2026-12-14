use typed_index_collections::{TiSlice, TiVec};

use super::{
    BuildscriptFile, Catalog, Configuration, ConfigurationId, Content, Dependency, DependencyNotation, Exclusive,
    Failure, Link, Module, ProjectId, Projects, Repository, RepositoryFile, Requested, Scope, ScriptFile, StrategyFile,
};

pub type Declared = (
    Vec<Vec<(Repository, Content)>>,
    Vec<Vec<String>>,
    Vec<usize>,
    Vec<Vec<(Requested, bool)>>,
    TiVec<ProjectId, Option<ProjectId>>,
    Vec<Exclusive>,
);

pub struct Buildscripts<'a> {
    projects: &'a Projects,
    plugins: Vec<RepositoryFile>,
    exclusive: Vec<Exclusive>,
    repositories: Vec<Vec<(Repository, Content)>>,
    names: Vec<Vec<String>>,
    counts: Vec<usize>,
    requests: Vec<Vec<(Requested, bool)>>,
    declared: Vec<(ProjectId, Vec<DependencyNotation>, Vec<DependencyNotation>)>,
}

pub struct Classpaths<'a> {
    projects: &'a Projects,
    declared: Declared,
    ids: Vec<ConfigurationId>,
    notations: Vec<(ProjectId, ConfigurationId, DependencyNotation)>,
}

impl<'a> Buildscripts<'a> {
    pub fn new(projects: &'a Projects, (plugins, exclusive): (Vec<RepositoryFile>, Vec<Exclusive>)) -> Self {
        Self {
            projects,
            plugins,
            exclusive,
            repositories: Vec::new(),
            names: Vec::new(),
            counts: Vec::new(),
            requests: Vec::new(),
            declared: Vec::new(),
        }
    }

    pub fn declare(&mut self, project: ProjectId, file: ScriptFile) {
        let ScriptFile {
            buildscript: BuildscriptFile {
                repositories,
                dependencies,
            },
            requests,
            requested,
        } = file;
        let (dir, root) = (self.projects.dir(project), self.projects.dir(Projects::ROOT));
        let plugins = if requested { &self.plugins[..] } else { &[] };
        let (mut names, mut plugin_names) = (Vec::new(), Vec::new());
        let located = repositories
            .iter()
            .map(|repository| repository.located(dir, &mut names))
            .collect::<Vec<_>>();
        let located = located
            .into_iter()
            .chain(
                plugins
                    .iter()
                    .map(|repository| repository.located(root, &mut plugin_names)),
            )
            .collect();
        names.append(&mut plugin_names);
        self.repositories.push(located);
        self.names.push(names);
        self.counts.push(plugins.len());
        let (requests, markers): (Vec<_>, Vec<_>) = requests
            .into_iter()
            .map(|(request, marker)| ((request, marker.is_some()), marker))
            .unzip();
        self.requests.push(requests);
        self.declared
            .push((project, dependencies.classpath, markers.into_iter().flatten().collect()));
    }

    pub fn configure(
        self,
        (configurations, links): (
            &mut TiVec<ConfigurationId, Configuration>,
            &mut TiVec<ConfigurationId, Link>,
        ),
    ) -> Classpaths<'a> {
        let projects = self.projects;
        let parents = projects
            .ids()
            .map(|project| {
                projects
                    .ids()
                    .find(|&known| projects.children(known).contains(&project))
            })
            .collect();
        let mut ids = Vec::with_capacity(self.declared.len());
        let mut notations = Vec::new();
        self.declared.into_iter().for_each(|(project, classpath, markers)| {
            let configuration = configurations.push_and_get_key(Configuration::script(project, None));
            links.push(unlocked());
            notations.extend(classpath.into_iter().map(|notation| (project, configuration, notation)));
            let detached = markers.into_iter().zip(1..).map(|(marker, index)| {
                links.push(unlocked());
                (
                    project,
                    configurations.push_and_get_key(Configuration::script(project, Some(index))),
                    marker,
                )
            });
            notations.extend(detached);
            ids.push(configuration);
        });
        let declared = (
            self.repositories,
            self.names,
            self.counts,
            self.requests,
            parents,
            self.exclusive,
        );
        Classpaths {
            projects,
            declared,
            ids,
            notations,
        }
    }
}

impl Classpaths<'_> {
    pub fn resolve(
        self,
        (configurations, catalog): (&TiSlice<ConfigurationId, Configuration>, &Catalog),
        pairs: &mut Vec<(ConfigurationId, Dependency)>,
    ) -> Result<Declared, Failure> {
        let Self {
            projects,
            declared,
            ids,
            notations,
        } = self;
        pairs.extend(ids.into_iter().map(|classpath| {
            let (module, version) = Module::banned();
            (classpath, Dependency::Constraint(module, version, None))
        }));
        notations
            .into_iter()
            .try_for_each(|(project, configuration, notation)| {
                let scope = Scope {
                    projects,
                    configurations,
                    catalog,
                    project,
                };
                scope
                    .resolve(notation, &mut |dependency| pairs.push((configuration, dependency)))
                    .map_err(|error| (project, error))
            })?;
        Ok(declared)
    }
}

fn unlocked() -> Link {
    let strategy = StrategyFile {
        dependency_locking: Some(false),
        ..StrategyFile::default()
    };
    (Vec::new(), Vec::new(), strategy, None, None)
}
