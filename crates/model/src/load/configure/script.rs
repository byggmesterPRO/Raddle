use typed_index_collections::{TiSlice, TiVec};

use super::{
    AttributeValue, BuildscriptFile, Catalog, Configuration, ConfigurationId, Content, Dependency, DependencyNotation,
    Exclusive, Failure, Link, Module, PluginRequest, ProjectId, Projects, Repository, RepositoryFile,
    ResolutionStrategy, Scope,
    Script, ScriptFile, Scripts, StrategyFile, TaskId, Usage, banned,
    config::{BANNED_LOG4J, CLASSPATH_ATTRIBUTES, CLASSPATH_CONFIGURATION, DETACHED_CONFIGURATION},
    scripts,
};

type Built = (Vec<ConfigurationId>, Vec<TaskId>, ResolutionStrategy);

type Declared = (ProjectId, Vec<DependencyNotation>, Vec<Option<DependencyNotation>>);

pub struct Buildscripts<'a> {
    projects: &'a Projects,
    plugins: Vec<RepositoryFile>,
    exclusive: Vec<Exclusive>,
    repositories: Vec<Vec<(Repository, Content)>>,
    names: Vec<Vec<String>>,
    counts: Vec<usize>,
    requests: Vec<Vec<PluginRequest>>,
    declared: Vec<Declared>,
}

pub struct Classpaths<'a> {
    projects: &'a Projects,
    scripts: Scripts,
    classpaths: Vec<(ConfigurationId, usize)>,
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
            .chain(plugins.iter().map(|repository| repository.located(root, &mut plugin_names)))
            .collect();
        names.append(&mut plugin_names);
        self.repositories.push(located);
        self.names.push(names);
        self.counts.push(plugins.len());
        let (requests, markers) = requests.into_iter().unzip();
        self.requests.push(requests);
        self.declared.push((project, dependencies.classpath, markers));
    }

    pub fn configure(
        self,
        (configurations, links): (&mut TiVec<ConfigurationId, Configuration>, &mut TiVec<ConfigurationId, Link>),
    ) -> Classpaths<'a> {
        let projects = self.projects;
        let parents = projects
            .ids()
            .map(|project| projects.ids().find(|&known| projects.children(known).contains(&project)))
            .collect();
        let (repositories, contents): (Vec<Vec<_>>, Vec<Vec<_>>) = self
            .repositories
            .into_iter()
            .map(|located| located.into_iter().unzip())
            .unzip();
        let located = (
            repositories.into_iter().collect(),
            self.names.into_iter().collect(),
            contents.into_iter().collect(),
        );
        let (scripts, markers) = scripts(located, TiVec::from(self.counts), (self.requests, parents), self.exclusive);
        let mut markers = markers.into_iter();
        let mut classpaths = Vec::with_capacity(self.declared.len());
        let mut notations = Vec::new();
        self.declared.into_iter().for_each(|(project, classpath, requested)| {
            let configuration = scripted(project, CLASSPATH_CONFIGURATION.to_owned(), Script::Classpath);
            let configuration = configurations.push_and_get_key(configuration);
            links.push(unlocked());
            notations.extend(classpath.into_iter().map(|notation| (project, configuration, notation)));
            let detached = requested
                .into_iter()
                .filter_map(|marker| {
                    let detached = markers.next().unwrap_or(false);
                    marker.filter(|_| detached)
                })
                .zip(1..)
                .map(|(marker, index)| {
                    links.push(unlocked());
                    let name = format!("{DETACHED_CONFIGURATION}{index}");
                    let detached = configurations.push_and_get_key(scripted(project, name, Script::Marker));
                    (project, detached, marker)
                });
            notations.extend(detached);
            classpaths.push((configuration, configurations.len() - usize::from(configuration) - 1));
        });
        Classpaths {
            projects,
            scripts,
            classpaths,
            notations,
        }
    }
}

impl Classpaths<'_> {
    pub fn extended(&self, mut built: Vec<Built>) -> Vec<Built> {
        self.classpaths.iter().for_each(|&(classpath, markers)| {
            let first = usize::from(classpath) + 1;
            built[usize::from(classpath)]
                .0
                .extend((first..first + markers).map(ConfigurationId::from));
        });
        built
    }

    pub fn resolve(
        self,
        (configurations, catalog): (&TiSlice<ConfigurationId, Configuration>, &Catalog),
        pairs: &mut Vec<(ConfigurationId, Dependency)>,
    ) -> Result<Scripts, Failure> {
        let (group, name, required, rejected) = BANNED_LOG4J;
        pairs.extend(self.classpaths.iter().map(|&(classpath, _)| {
            let module = Module::new(group.to_owned(), name.to_owned());
            (classpath, Dependency::Constraint(module, banned(required, rejected), None))
        }));
        let Self {
            projects,
            scripts,
            notations,
            ..
        } = self;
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
        Ok(scripts)
    }
}

fn scripted(project: ProjectId, name: String, script: Script) -> Configuration {
    let attributes = match script {
        Script::Classpath => CLASSPATH_ATTRIBUTES
            .iter()
            .map(|&(name, value)| (name.to_owned(), AttributeValue::Text(value.to_owned())))
            .collect(),
        Script::Marker => Vec::new(),
    };
    Configuration {
        project,
        name,
        description: None,
        transitive: script == Script::Classpath,
        usage: Usage {
            resolvable: true,
            consumable: false,
            declarable: true,
        },
        attributes,
        consistent: None,
        excludes: Vec::new(),
        target_jvm: None,
        script: Some(script),
    }
}

fn unlocked() -> Link {
    let strategy = StrategyFile {
        dependency_locking: Some(false),
        ..StrategyFile::default()
    };
    (Vec::new(), Vec::new(), strategy, None, None)
}
