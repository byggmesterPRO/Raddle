use std::{iter, path::Path as FsPath};

use itertools::Itertools;
use typed_index_collections::TiVec;

use super::{
    AttributeValue, BuildscriptFile, Configuration, ConfigurationId, DependencyNotation, IvyRepository, IvyRoot, Link,
    PluginRequest, ProjectId, Repository, RepositoryFile, ResolutionStrategy, Script, ScriptFile, Scripts,
    StrategyFile, TaskId, Usage,
    config::{
        CLASSPATH_ATTRIBUTES, CLASSPATH_CONFIGURATION, DETACHED_CONFIGURATION, GOOGLE_URL, MAVEN_CENTRAL_URL,
        PLUGIN_PORTAL_URL,
    },
};

pub type Classpath = Vec<(ConfigurationId, Vec<DependencyNotation>)>;

type Built = (Vec<ConfigurationId>, Vec<TaskId>, ResolutionStrategy);

pub struct Buildscripts<'a> {
    plugins: &'a [RepositoryFile],
    root: &'a FsPath,
    repositories: Vec<Vec<Repository>>,
    names: Vec<Vec<String>>,
    counts: Vec<usize>,
    requests: Vec<Vec<PluginRequest>>,
    parents: Vec<(ConfigurationId, usize)>,
}

impl<'a> Buildscripts<'a> {
    pub const fn new(plugins: &'a [RepositoryFile], root: &'a FsPath) -> Self {
        Self {
            plugins,
            root,
            repositories: Vec::new(),
            names: Vec::new(),
            counts: Vec::new(),
            requests: Vec::new(),
            parents: Vec::new(),
        }
    }

    pub fn declare(
        &mut self,
        (project, dir): (ProjectId, &FsPath),
        file: ScriptFile,
        (configurations, links): (&mut TiVec<ConfigurationId, Configuration>, &mut TiVec<ConfigurationId, Link>),
    ) -> Classpath {
        let ScriptFile {
            buildscript: BuildscriptFile {
                repositories,
                dependencies,
            },
            requests,
            requested,
        } = file;
        let (root, plugins) = (self.root, if requested { self.plugins } else { &[] });
        let mut names = Vec::new();
        self.repositories.push(
            repositories
                .iter()
                .map(|repository| (repository, dir))
                .chain(plugins.iter().map(|repository| (repository, root)))
                .map(|(repository, dir)| repository.located(dir, &mut names).0)
                .collect(),
        );
        self.names.push(names);
        self.counts.push(plugins.len());
        let (requests, markers): (Vec<_>, Vec<_>) = requests.into_iter().unzip();
        self.requests.push(requests);
        let classpath = scripted(project, CLASSPATH_CONFIGURATION.to_owned(), Script::Classpath);
        let classpath = configurations.push_and_get_key(classpath);
        links.push(unlocked());
        self.parents.push((classpath, markers.len()));
        iter::once((classpath, dependencies.classpath))
            .chain(markers.into_iter().zip(1..).map(|(marker, index)| {
                links.push(unlocked());
                let name = format!("{DETACHED_CONFIGURATION}{index}");
                (configurations.push_and_get_key(scripted(project, name, Script::Marker)), vec![marker])
            }))
            .collect()
    }

    pub fn extended(&self, mut built: Vec<Built>) -> Vec<Built> {
        self.parents.iter().for_each(|&(classpath, markers)| {
            let first = usize::from(classpath) + 1;
            built[usize::from(classpath)]
                .0
                .extend((first..first + markers).map(ConfigurationId::from));
        });
        built
    }

    pub fn finish(self) -> Scripts {
        let mut names = Vec::new();
        let searched = self
            .plugins
            .iter()
            .map(|repository| {
                let (located, _) = repository.located(self.root, &mut names);
                described(&located, names.last().map_or_default(String::as_str))
            })
            .collect();
        Scripts::new(
            (self.repositories.into_iter().collect(), self.names.into_iter().collect()),
            TiVec::from(self.counts),
            self.requests.into_iter().collect(),
            searched,
        )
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

fn described(repository: &Repository, name: &str) -> String {
    match repository {
        Repository::Remote(url, _) if [MAVEN_CENTRAL_URL, GOOGLE_URL, PLUGIN_PORTAL_URL].contains(&url.as_str()) => {
            name.to_owned()
        }
        Repository::Remote(url, _)
        | Repository::Ivy(IvyRepository {
            root: IvyRoot::Url(url),
            ..
        }) => format!("{name}({url})"),
        Repository::Maven(path)
        | Repository::Ivy(IvyRepository {
            root: IvyRoot::Path(path),
            ..
        }) => format!("{name}(file:{}/)", path.display()),
        Repository::FlatDir(dirs) => format!("{name}({})", dirs.iter().map(|dir| dir.display()).format(", ")),
        Repository::MavenLocal => name.to_owned(),
    }
}
