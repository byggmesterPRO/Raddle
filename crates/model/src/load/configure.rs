mod link;
mod modules;
mod scope;
mod script;

use std::collections::BTreeMap;

use raddle_rows::Rows;
use typed_index_collections::{TiSlice, TiVec};

use link::{Link, configuration, local};
use modules::{ProjectFiles, project_dependencies, strategies_of};
use scope::Scope;
use script::{Buildscripts, Classpaths};

use super::{
    AttributeValue, Catalog, Configuration, ConfigurationId, Configurations, Dependency, FilePattern, LoadError,
    LoadErrorKind, Module, Options, Path, ProjectId, Projects, ReferenceError, Repository, TaskId,
    config,
    dependencies::StrategyFile,
    dependencies::{
        AttributesSchemaFile, BuildscriptFile, CatalogEntry, ComponentFile, ConfigurationFile, DependencyFile,
        DependencyNotation, ExclusiveFile, ModuleFile, RepositoryFile, ScriptFile, TransformFile,
    },
    dependency::{assembled, banned, position, scripts},
    dependency::{
        AttributeSchema, ComponentRule, Content, Exclusive, PluginRequest, Script, Scripts, Transform, Usage,
    },
    error::Source,
    file::{Reference, Unresolved},
    resolution::{Locking, Replacement, ResolutionStrategy, Strategies},
    resolve::Declared,
    strategy,
};

type Failure = (ProjectId, Unresolved);

pub fn configurations(
    projects: &Projects,
    files: TiVec<ProjectId, DependencyFile>,
    repositories: (&[RepositoryFile], (Vec<RepositoryFile>, Vec<Exclusive>)),
    declared: &Declared,
    catalog: Catalog,
    sources: &mut TiVec<ProjectId, Option<Source>>,
    jvm: &[bool],
) -> Result<(Configurations, Strategies), LoadError> {
    let (mut configurations, links, repositories, declarations, scripts) = split(projects, files, repositories)?;
    let consistent = link::references(&configurations, &links, (declared, projects));
    let built = links
        .into_iter_enumerated()
        .map(|(id, (extends_from, artifacts, strategy, _, _))| {
            let project = configurations[id].project;
            let parents = extends_from
                .iter()
                .map(|reference| local(&configurations, project, reference))
                .collect::<Result<Vec<_>, _>>();
            let tasks = artifacts
                .iter()
                .map(|reference| declared.task(projects, project, reference))
                .collect::<Result<Vec<_>, _>>();
            parents
                .and_then(|parents| Ok((parents, tasks?, strategy::resolve(strategy, projects, project)?)))
                .map_err(|error| (project, error))
        })
        .collect::<Result<Vec<_>, Failure>>();
    let built = built.map(|built| scripts.extended(built));
    let dependencies = built.and_then(|built| {
        let mut pairs = Vec::new();
        declare(projects, (&configurations, &catalog), declarations, &mut pairs)?;
        let scripts = scripts.resolve((&configurations, &catalog), &mut pairs)?;
        Ok((built, pairs, scripts))
    });
    let dependencies = dependencies.and_then(|(built, pairs, scripts)| {
        Ok((
            built,
            pairs,
            scripts,
            project_dependencies(repositories, jvm)?,
            consistent?,
        ))
    });
    let (built, pairs, scripts, declared, consistent) =
        dependencies.map_err(|(project, Unresolved { reason, span })| {
            let src = sources[project].take().expect("dependencies come from a build file");
            LoadError::from(LoadErrorKind::Reference { reason, src, span })
        })?;
    configurations
        .iter_mut()
        .zip(consistent)
        .for_each(|(configuration, (consistent, target_jvm))| {
            configuration.consistent = consistent;
            configuration.target_jvm = target_jvm;
        });
    let count = configurations.len();
    let (links, strategies): (Vec<_>, TiVec<ConfigurationId, _>) = built
        .into_iter()
        .map(|(parents, tasks, strategy)| ((parents, tasks), strategy))
        .unzip();
    let (repositories, modules): (Vec<_>, Vec<_>) = declared.into_iter().unzip();
    let (repositories, names): (Vec<_>, Vec<_>) = repositories.into_iter().unzip();
    link::acyclic(
        projects,
        &configurations,
        links.iter().map(|(parents, _)| parents.as_slice()),
    )?;
    let configurations = assembled(
        configurations,
        (
            links.iter().map(|(parents, _)| parents.iter().copied()).collect(),
            links.iter().map(|(_, tasks)| tasks.iter().copied()).collect(),
        ),
        Rows::grouped(count, pairs),
        (repositories.into_iter().collect(), names.into_iter().collect()),
        (catalog, scripts),
    );
    let strategies = strategies_of(strategies, modules, jvm);
    Ok((configurations, strategies))
}

fn declare(
    projects: &Projects,
    (configurations, catalog): (&TiSlice<ConfigurationId, Configuration>, &Catalog),
    declarations: TiVec<ProjectId, (Notations, Notations)>,
    pairs: &mut Vec<(ConfigurationId, Dependency)>,
) -> Result<(), Failure> {
    declarations
        .into_iter_enumerated()
        .try_for_each(|(project, (dependencies, constraints))| {
            let scope = Scope {
                projects,
                configurations,
                catalog,
                project,
            };
            let declared = dependencies.into_iter().map(|entry| (false, entry));
            declared
                .chain(constraints.into_iter().map(|entry| (true, entry)))
                .try_for_each(|(constraint, (key, notations))| {
                    let configuration = local(configurations, project, &key)?;
                    if !notations.is_empty() {
                        link::declarable(&configurations[configuration], &key, constraint)?;
                    }
                    notations.into_iter().try_for_each(|notation| {
                        if constraint {
                            scope
                                .constrain(notation, &key)
                                .map(|dependency| pairs.push((configuration, dependency)))
                        } else {
                            scope.resolve(notation, &mut |dependency| pairs.push((configuration, dependency)))
                        }
                    })
                })
                .map_err(|error| (project, error))
        })
}

fn split<'a>(
    projects: &'a Projects,
    files: TiVec<ProjectId, DependencyFile>,
    (init, plugins): (&[RepositoryFile], (Vec<RepositoryFile>, Vec<Exclusive>)),
) -> Result<Split<'a>, LoadError> {
    let mut configurations = TiVec::<ConfigurationId, Configuration>::new();
    let mut links = TiVec::<ConfigurationId, Link>::new();
    let mut repositories = Vec::with_capacity(files.len());
    let mut declarations = TiVec::<ProjectId, _>::with_capacity(files.len());
    let mut scripts = Buildscripts::new(projects, plugins);
    files.into_iter_enumerated().try_for_each(|(project, file)| {
        let DependencyFile {
            repositories: declared,
            configurations: configuration_files,
            dependencies,
            constraints,
            modules,
            components,
            locking,
            attributes_schema,
            transforms,
            exclusive_content,
            script,
        } = file;
        let dir = projects.dir(project);
        let mut names = Vec::new();
        let (located, contents) = init
            .iter()
            .chain(&declared)
            .map(|repository| repository.located(dir, &mut names))
            .unzip();
        repositories.push(ProjectFiles {
            repositories: located,
            names,
            contents,
            exclusive: exclusive_content,
            modules,
            components,
            locking: strategy::locking(dir, locking),
            schema: attributes_schema,
            transforms,
        });
        configuration_files.into_iter().try_for_each(|(name, file)| {
            let (configuration, link) =
                configuration(project, name.into_string(), file).map_err(|(method, value, name)| {
                    LoadErrorKind::LockedUsage {
                        method,
                        value,
                        configuration: format!("configuration '{}'", projects.path(project).child(&name)),
                    }
                })?;
            configurations.push(configuration);
            links.push(link);
            Ok::<(), LoadError>(())
        })?;
        scripts.declare(project, script);
        declarations.push((dependencies, constraints));
        Ok::<(), LoadError>(())
    })?;
    let scripts = scripts.configure((&mut configurations, &mut links));
    Ok((configurations, links, repositories, declarations, scripts))
}

type Notations = BTreeMap<Reference, Vec<DependencyNotation>>;

type Split<'a> = (
    TiVec<ConfigurationId, Configuration>,
    TiVec<ConfigurationId, Link>,
    Vec<ProjectFiles>,
    TiVec<ProjectId, (Notations, Notations)>,
    Classpaths<'a>,
);
