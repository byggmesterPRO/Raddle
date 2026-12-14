use std::{iter, marker::PhantomData};

use typed_index_collections::{TiSlice, TiVec};

use super::{
    AttributeValue, BuildscriptFile, Catalog, Configuration, ConfigurationId, Content, Dependency, DependencyNotation,
    Exclusive, Failure, Link, Module, PluginRequest, ProjectId, Projects, Repository, RepositoryFile,
    ResolutionStrategy, Scope, Script, ScriptFile, Scripts, StrategyFile, TaskId, Usage, banned,
    config::{BANNED_LOG4J, CLASSPATH_ATTRIBUTES, CLASSPATH_CONFIGURATION, DETACHED_CONFIGURATION},
};

type Built = (Vec<ConfigurationId>, Vec<TaskId>, ResolutionStrategy);

pub struct Declaring;

pub struct Extended;

pub struct Buildscripts<'a, State> {
    projects: &'a Projects,
    plugins: Vec<RepositoryFile>,
    exclusive: Vec<Exclusive>,
    repositories: Vec<Vec<(Repository, Content)>>,
    names: Vec<Vec<String>>,
    counts: Vec<usize>,
    requests: Vec<Vec<PluginRequest>>,
    classpaths: Vec<(ConfigurationId, usize)>,
    notations: Vec<(ProjectId, ConfigurationId, DependencyNotation)>,
    state: PhantomData<State>,
}

impl<'a> Buildscripts<'a, Declaring> {
    pub fn new(projects: &'a Projects, (plugins, exclusive): (Vec<RepositoryFile>, Vec<Exclusive>)) -> Self {
        Self {
            projects,
            plugins,
            exclusive,
            repositories: Vec::new(),
            names: Vec::new(),
            counts: Vec::new(),
            requests: Vec::new(),
            classpaths: Vec::new(),
            notations: Vec::new(),
            state: PhantomData,
        }
    }

    pub fn declare(
        &mut self,
        project: ProjectId,
        file: ScriptFile,
        (configurations, links): (
            &mut TiVec<ConfigurationId, Configuration>,
            &mut TiVec<ConfigurationId, Link>,
        ),
    ) {
        let ScriptFile {
            buildscript: BuildscriptFile {
                repositories,
                dependencies,
            },
            mut requests,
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
        requests
            .iter_mut()
            .for_each(|(request, _)| request.on_classpath(self.ancestor(project, request)));
        let classpath = scripted(project, CLASSPATH_CONFIGURATION.to_owned(), Script::Classpath);
        let classpath = configurations.push_and_get_key(classpath);
        links.push(unlocked());
        let notations = dependencies
            .classpath
            .into_iter()
            .map(|notation| (project, classpath, notation));
        let markers = requests
            .iter_mut()
            .filter_map(|(request, marker)| marker.take().filter(|_| request.is_marker()))
            .zip(1..)
            .map(|(marker, index)| {
                links.push(unlocked());
                let name = format!("{DETACHED_CONFIGURATION}{index}");
                (
                    project,
                    configurations.push_and_get_key(scripted(project, name, Script::Marker)),
                    marker,
                )
            });
        self.notations.extend(notations.chain(markers));
        let count = configurations.len() - usize::from(classpath) - 1;
        self.classpaths.push((classpath, count));
        self.requests
            .push(requests.into_iter().map(|(request, _)| request).collect());
    }

    fn ancestor(&self, project: ProjectId, request: &PluginRequest) -> Option<&PluginRequest> {
        iter::successors(self.parent(project), |&parent| self.parent(parent)).find_map(|ancestor| {
            self.requests
                .get(usize::from(ancestor))?
                .iter()
                .find(|known| known.provides(request))
        })
    }

    fn parent(&self, project: ProjectId) -> Option<ProjectId> {
        self.projects
            .ids()
            .find(|&known| self.projects.children(known).contains(&project))
    }

    pub fn extend<E>(self, built: Result<Vec<Built>, E>) -> (Buildscripts<'a, Extended>, Result<Vec<Built>, E>) {
        let built = built.map(|mut built| {
            self.classpaths.iter().for_each(|&(classpath, markers)| {
                let first = usize::from(classpath) + 1;
                built[usize::from(classpath)]
                    .0
                    .extend((first..first + markers).map(ConfigurationId::from));
            });
            built
        });
        let Self {
            projects,
            plugins,
            exclusive,
            repositories,
            names,
            counts,
            requests,
            classpaths,
            notations,
            state: _,
        } = self;
        let extended = Buildscripts {
            projects,
            plugins,
            exclusive,
            repositories,
            names,
            counts,
            requests,
            classpaths,
            notations,
            state: PhantomData,
        };
        (extended, built)
    }
}

impl Buildscripts<'_, Extended> {
    pub fn resolve(
        self,
        (configurations, catalog): (&TiSlice<ConfigurationId, Configuration>, &Catalog),
        pairs: &mut Vec<(ConfigurationId, Dependency)>,
    ) -> Result<Scripts, Failure> {
        let (group, name, required, rejected) = BANNED_LOG4J;
        pairs.extend(self.classpaths.iter().map(|&(classpath, _)| {
            let module = Module::new(group.to_owned(), name.to_owned());
            (
                classpath,
                Dependency::Constraint(module, banned(required, rejected), None),
            )
        }));
        let projects = self.projects;
        self.notations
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
        let (repositories, contents) = self
            .repositories
            .into_iter()
            .map(|located| located.into_iter().unzip::<_, _, Vec<_>, Vec<_>>())
            .unzip::<_, _, Vec<_>, Vec<_>>();
        Ok(Scripts::new(
            (
                repositories.into_iter().collect(),
                self.names.into_iter().collect(),
                contents.into_iter().collect(),
            ),
            TiVec::from(self.counts),
            self.requests.into_iter().collect(),
            self.exclusive,
        ))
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
