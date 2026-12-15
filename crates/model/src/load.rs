use std::{
    borrow::Cow,
    fs,
    io::ErrorKind,
    path::{Path as FsPath, PathBuf},
};

use itertools::Itertools;
use miette::NamedSource;
use serde::de::DeserializeOwned;
use typed_index_collections::TiVec;

mod apply;
mod catalog;
mod configure;
mod dependencies;
mod file;
mod init;
mod plugins;
mod resolve;
mod strategy;

use apply::TaskFiles;
use catalog::CatalogFile;
use dependencies::{DependencyFile, Feature, JavaFile};
use file::{BuildFile, PublishingFile, resolved};
pub use init::user_home;
use init::{Init, Loaded};
use plugins::{BaseFile, Convention, Plugin, PluginManagementFile, extension};
use toml::Spanned;

use super::{
    Action, AttributeValue, Build, Builtin, CapabilityRequest, CatalogError, Command, Compatibility, Compile,
    Configuration, ConfigurationId, Configurations, Copied, Credentials, Exclude, FilePattern, FileSource,
    IvyRepository, IvyRoot, JavaVersion, Javadoc, Launch, LoadError, LoadErrorKind, Module, ModuleDependency,
    NotationError, Path, ProjectId, Projects, Properties, Property, Provider, PublicationId, Publish, PublishingAction,
    ReferenceError, Relation, Repository, RepositoryId, Scope, StartParameter, StartScripts, TaskId, TaskSpec, Tasks,
    Test, Toolchains, action,
    config::{
        self, BASE_EXTENSION, BUILD_FILE, CATALOG_FILE, DESCRIPTION, GROUP, JAVA_EXTENSION, PUBLISHING_EXTENSION,
        SIGNING_EXTENSION, VERSION,
    },
    dependency::{
        self, Catalog, CatalogPlugin, CatalogVersion, Dependency, Library, Options, RichVersion, VersionConstraint,
    },
    error::{self, Source},
    name::{self, Name},
    project, publishing, resolution, task,
};

pub fn load(start: &FsPath, parameter: StartParameter) -> Result<(Build, ProjectId), LoadError> {
    let start = canonical(start)?;
    let init = Init::execute(&start, &parameter)?;
    let (layout, management) = file::layout(&start)?;
    let Some(current) = layout
        .dirs()
        .position(|dir| canonical(dir).is_ok_and(|dir| dir == start))
    else {
        return Err(LoadErrorKind::OutsideBuild {
            dir: start,
            root_name: layout.into_root_name(),
        }
        .into());
    };
    let mut init = init.loaded()?;
    let catalog = catalog(&layout.dirs()[Projects::ROOT])?;
    let Declarations {
        default_tasks,
        assigned,
        plugins,
        mut sources,
        bases,
        tasks,
        dependencies,
        publishing,
    } = documents(&layout, (&catalog, &management), &init)?;
    let rules = plugins
        .iter()
        .map(|plugins| plugins.iter().flat_map(|plugin| plugin.rules()).copied())
        .collect();
    let status = plugins.iter().map(|plugins| plugins::status(plugins)).collect();
    let (projects, included, modules) = layout.into_projects(default_tasks, status);
    let properties = Properties::load(&projects, parameter, (assigned, init.take_applied()))?;
    let declared = resolve::declare(&projects, tasks, (&plugins, publishing, &properties, &modules), bases)?;
    let jvm = plugins
        .iter()
        .map(|plugins| plugins.iter().any(|plugin| plugin.applies(Convention::JvmEcosystem)))
        .collect::<Vec<_>>();
    let (configurations, strategies) = configure::configurations(
        &projects,
        dependencies,
        (init.repositories(), management.into_repositories()),
        &declared,
        catalog,
        &mut sources,
        &jvm,
    )?;
    let (tasks, publications, toolchains) = declared.finish(
        (&projects, &properties, &included),
        &configurations,
        (&mut sources, rules),
    )?;
    Ok((
        Build {
            projects,
            tasks,
            configurations,
            strategies,
            properties,
            toolchains,
            publications,
            included,
        },
        current,
    ))
}

#[derive(Default)]
struct Declarations {
    default_tasks: TiVec<ProjectId, (Vec<String>, Option<Provider>)>,
    assigned: TiVec<ProjectId, Vec<Property>>,
    plugins: TiVec<ProjectId, Vec<Plugin>>,
    sources: TiVec<ProjectId, Option<Source>>,
    bases: TiVec<ProjectId, Option<(BaseFile, JavaFile)>>,
    tasks: TiVec<ProjectId, TaskFiles>,
    dependencies: TiVec<ProjectId, DependencyFile>,
    publishing: TiVec<ProjectId, Option<PublishingFile>>,
}

fn documents(
    layout: &project::Layout,
    (catalog, management): (&Catalog, &PluginManagementFile),
    init: &Loaded,
) -> Result<Declarations, LoadError> {
    layout
        .named()
        .map(|(dir, name)| {
            read::<BuildFile>(&dir.join(BUILD_FILE)).and_then(|file| {
                file.map_or_else(
                    || init.bare(name),
                    |file| declaration(file, (catalog, management, name), init),
                )
            })
        })
        .process_results(|declarations| {
            declarations.fold(Declarations::default(), |mut all, declaration| {
                let ((default_tasks, assigned), (plugins, base), source, tasks, (dependencies, published)) =
                    declaration;
                all.bases.push(base);
                all.default_tasks.push(default_tasks);
                all.assigned.push(assigned);
                all.plugins.push(plugins);
                all.sources.push(source);
                all.tasks.push(tasks);
                all.dependencies.push(dependencies);
                all.publishing.push(published);
                all
            })
        })
}

type Declaration = (
    ((Vec<String>, Option<Provider>), Vec<Property>),
    (Vec<Plugin>, Option<(BaseFile, JavaFile)>),
    Option<Source>,
    TaskFiles,
    (DependencyFile, Option<PublishingFile>),
);

fn duplicate(name: Name<name::Task>) -> LoadError {
    LoadErrorKind::DuplicateTask(Cow::Owned(name.into_string())).into()
}

fn declaration(
    (source, file): (Source, BuildFile),
    (catalog, management, name): (&Catalog, &PluginManagementFile, &str),
    init: &Loaded,
) -> Result<Declaration, LoadError> {
    let BuildFile {
        plugins,
        buildscript,
        group,
        version,
        description,
        default_tasks,
        tasks,
        repositories,
        configurations,
        dependencies,
        constraints,
        modules,
        components,
        dependency_locking,
        attributes_schema,
        transforms,
        exclusive_content,
        java,
        base,
        application,
        java_platform,
        gradle_plugin,
        publishing,
        signing,
    } = file;
    let applied = (init.plugins().to_vec(), source.inner().as_str());
    match plugins::requests(plugins, buildscript, (catalog, management), applied) {
        Ok((plugins, script)) => {
            if let Some(java) = java.as_ref().filter(|_| !plugins.contains(&Plugin::Java)) {
                return Err(extension(JAVA_EXTENSION, java.span(), source));
            }
            if let Some(publishing) = publishing.as_ref().filter(|_| !plugins.contains(&Plugin::Publishing)) {
                return Err(extension(PUBLISHING_EXTENSION, publishing.span(), source));
            }
            if let Some(signing) = signing.as_ref().filter(|_| !plugins.contains(&Plugin::Signing)) {
                return Err(extension(SIGNING_EXTENSION, signing.span(), source));
            }
            let publishing = match (publishing.map(Spanned::into_inner), signing.map(Spanned::into_inner)) {
                (publishing, None) => publishing,
                (publishing, Some(signing)) => Some(publishing.unwrap_or_default().signed(signing)),
            };
            let java = java.map_or_default(Spanned::into_inner);
            let features = (&plugins[..], java.features());
            let (mut tasks, mut configurations) = apply::apply(features, tasks, configurations).map_err(duplicate)?;
            let project = (name, description.as_deref());
            let (source, main_class) = apply::application(application, &plugins, (&mut tasks, project), source)?;
            let source = apply::platform(java_platform, &plugins, (&configurations, &dependencies), source)?;
            let (source, publishing) = apply::gradle_plugin(gradle_plugin, &plugins, (&mut tasks, publishing), source)?;
            if let Some(consistency) = java.consistent_resolution {
                consistency.apply(&mut configurations);
            }
            let dependencies = DependencyFile {
                repositories,
                configurations,
                dependencies,
                constraints,
                modules,
                components,
                locking: dependency_locking,
                attributes_schema,
                transforms,
                exclusive_content,
                script,
            };
            let assigned = [(GROUP, group), (VERSION, version), (DESCRIPTION, description)]
                .into_iter()
                .filter_map(|(name, value)| Some((name.to_owned(), value?)))
                .collect();
            let base = match (base, plugins.contains(&Plugin::Base)) {
                (Some(base), false) => return Err(extension(BASE_EXTENSION, base.span(), source)),
                (base, true) => Some((base.map_or_default(Spanned::into_inner), java)),
                (None, false) => None,
            };
            Ok((
                ((default_tasks, main_class), assigned),
                (plugins, base),
                Some(source),
                tasks,
                (dependencies, publishing),
            ))
        }
        Err((rejected, span)) => Err(rejected.into_error(source, span).into()),
    }
}

fn catalog(root: &FsPath) -> Result<Catalog, LoadError> {
    read::<CatalogFile>(&root.join(CATALOG_FILE))?.map_or_else(
        || Ok(Catalog::default()),
        |(_, file)| Catalog::try_from(file).map_err(LoadError::from),
    )
}

fn canonical(path: &FsPath) -> Result<PathBuf, LoadError> {
    dunce::canonicalize(path).map_err(|source| {
        LoadErrorKind::Read {
            path: path.to_path_buf(),
            source,
        }
        .into()
    })
}

fn read<T: DeserializeOwned>(path: &FsPath) -> Result<Option<(Source, T)>, LoadError> {
    let text = match fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        text => text.map_err(|source| LoadErrorKind::Read {
            path: path.to_path_buf(),
            source,
        })?,
    };
    let name = path.display().to_string();
    match toml::from_str(&text) {
        Ok(value) => Ok(Some((NamedSource::new(name, text), value))),
        Err(error) => Err(LoadErrorKind::Syntax {
            message: error.message().to_owned(),
            span: error.span().map(Into::into),
            src: NamedSource::new(name, text),
        }
        .into()),
    }
}
