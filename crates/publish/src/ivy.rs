use std::{
    fmt::{self, Display, Formatter},
    time::SystemTime,
};

use itertools::Itertools;
use raddle_deps::Selector;
use raddle_model::{Build, Configuration, Coordinates, Declared, Exclude, Publication, PublicationId, TaskId};

use super::{
    component::{self, Variant},
    config::{
        API_VARIANTS, COMPILE_CONF, CONF_MAPPING, DEFAULT_CONF, DEFAULT_TYPE, GRADLE_METADATA_MARKER,
        INTEGRATION_STATUS, IVY_MODULE, IVY_MODULE_VERSION, LIST_SEPARATOR, MAVEN_NAMESPACE, NON_TRANSITIVE,
        OPTIONAL_VARIANTS, PUBLIC_VISIBILITY, RUNTIME_CONF, RUNTIME_VARIANTS, XML_DECLARATION,
    },
    error::Failure,
    ivy_artifact::artifacts,
    metadata::Stamp,
    xml::{attribute, close, comment, end, start},
};

fn conf(variant: &str) -> &str {
    if API_VARIANTS.contains(&variant) {
        COMPILE_CONF
    } else if RUNTIME_VARIANTS.contains(&variant) {
        RUNTIME_CONF
    } else {
        variant
    }
}

fn exclude(f: &mut Formatter<'_>, depth: usize, exclude: &Exclude, conf: Option<&str>) -> fmt::Result {
    start(f, depth, "exclude")?;
    exclude.group().map_or(Ok(()), |group| attribute(f, "org", group))?;
    exclude
        .module()
        .map_or(Ok(()), |module| attribute(f, "module", module))?;
    conf.map_or(Ok(()), |conf| attribute(f, "conf", conf))?;
    end(f)
}

#[derive(Debug)]
struct Dependency<'a> {
    org: &'a str,
    name: &'a str,
    rev: &'a str,
    conf: (&'a str, &'a str),
    constraint: Option<&'a str>,
    transitive: bool,
    artifact: Option<(&'a str, Option<&'a str>)>,
    excludes: &'a [Exclude],
}

impl Dependency<'_> {
    fn write(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        let (from, to) = self.conf;
        start(f, depth, "dependency")?;
        attribute(f, "org", self.org)?;
        attribute(f, "name", self.name)?;
        attribute(f, "rev", self.rev)?;
        attribute(f, "conf", format_args!("{from}{CONF_MAPPING}{to}"))?;
        self.constraint
            .map_or(Ok(()), |constraint| attribute(f, "revConstraint", constraint))?;
        if !self.transitive {
            attribute(f, "transitive", NON_TRANSITIVE)?;
        }
        let children = (self.artifact.is_some() || !self.excludes.is_empty()).then_some(|f: &mut Formatter<'_>| {
            self.artifact.map_or(Ok(()), |(kind, classifier)| {
                start(f, depth + 1, "artifact")?;
                attribute(f, "name", self.name)?;
                attribute(f, "type", kind)?;
                attribute(f, "ext", kind)?;
                classifier.map_or(Ok(()), |classifier| attribute(f, "m:classifier", classifier))?;
                end(f)
            })?;
            self.excludes
                .iter()
                .try_for_each(|excluded| exclude(f, depth + 1, excluded, None))
        });
        close(f, (depth, "dependency"), children)
    }
}

fn dependency<'a>(build: &'a Build, from: &'a str, declared: Declared<'a>) -> Result<Option<Dependency<'a>>, Failure> {
    Ok(Some(match declared {
        Declared::Module {
            module,
            version,
            artifact,
            transitive,
            excludes,
            ..
        } => {
            let rev = component::requested(version);
            Dependency {
                org: module.group(),
                name: module.name(),
                rev: rev.unwrap_or_default(),
                conf: (from, DEFAULT_CONF),
                constraint: rev.filter(|rev| Selector::parse(rev).is_dynamic()),
                transitive,
                artifact: artifact.map(|(classifier, extension)| (extension.unwrap_or(DEFAULT_TYPE), classifier)),
                excludes,
            }
        }
        Declared::Project(project, target, _) => {
            let Coordinates {
                group,
                artifact,
                version,
            } = component::project_coordinates(build, project)?;
            let to = target.map_or(DEFAULT_CONF, |target| conf(build.configurations().get(target).name()));
            Dependency {
                org: group,
                name: artifact,
                rev: version,
                conf: (from, to),
                constraint: None,
                transitive: true,
                artifact: None,
                excludes: &[],
            }
        }
        Declared::Files(_) | Declared::Constraint { .. } | Declared::ProjectConstraint(..) => return Ok(None),
    }))
}

pub struct IvyDescriptor<'a> {
    build: &'a Build,
    publication: &'a Publication,
    marker: bool,
    tasks: Vec<TaskId>,
    configurations: Vec<&'a str>,
    dependencies: Vec<Dependency<'a>>,
    published: SystemTime,
}

impl<'a> IvyDescriptor<'a> {
    pub fn new(build: &'a Build, id: PublicationId) -> Result<Self, Failure> {
        let publication = build.publications().get(id);
        let variants = || component::variants(build, publication);
        let mut configurations = publication
            .component()
            .map(|_| DEFAULT_CONF)
            .into_iter()
            .chain(variants().map(|variant| conf(variant.name)))
            .collect::<Vec<_>>();
        configurations.sort_unstable();
        configurations.dedup();
        let dependencies = variants()
            .flat_map(|variant| {
                build
                    .configurations()
                    .dependencies(variant.configuration)
                    .map(move |declared| dependency(build, conf(variant.name), declared))
            })
            .filter_map(Result::transpose)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            build,
            publication,
            marker: build.publications().publishes_metadata(id),
            tasks: component::component_tasks(build, publication),
            configurations,
            dependencies,
            published: SystemTime::now(),
        })
    }

    fn variants(&self) -> impl Iterator<Item = Variant<'a>> {
        component::variants(self.build, self.publication)
    }

    fn excludes(&self, variant: Variant<'a>) -> impl Iterator<Item = &'a Exclude> {
        let mut seen = Vec::new();
        self.build
            .configurations()
            .hierarchy(variant.configuration)
            .flat_map(Configuration::excludes)
            .filter(move |exclude| {
                let first = !seen.contains(exclude);
                seen.push(*exclude);
                first
            })
    }

    fn write_configurations(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let extending = || {
            self.variants()
                .filter(|variant| !OPTIONAL_VARIANTS.contains(&variant.name) && !API_VARIANTS.contains(&variant.name))
                .map(|variant| conf(variant.name))
        };
        let extended = || {
            extending()
                .enumerate()
                .filter(move |&(index, name)| !extending().take(index).any(|known| known == name))
                .map(|(_, name)| name)
        };
        self.configurations.iter().try_for_each(|&name| {
            start(f, 2, "conf")?;
            attribute(f, "name", name)?;
            attribute(f, "visibility", PUBLIC_VISIBILITY)?;
            if name == DEFAULT_CONF && extended().next().is_some() {
                attribute(f, "extends", extended().format(LIST_SEPARATOR))?;
            }
            end(f)
        })
    }

    fn write_publications(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let configurations = self.build.configurations();
        artifacts(self.build, self.publication, &self.tasks).try_for_each(|(task, published)| {
            let confs = self
                .variants()
                .filter(|variant| {
                    configurations
                        .artifacts(variant.configuration)
                        .any(|known| known == task)
                })
                .map(|variant| conf(variant.name));
            published.write(f, confs.format(LIST_SEPARATOR))
        })
    }

    fn write_dependencies(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.dependencies
            .iter()
            .try_for_each(|dependency| dependency.write(f, 2))?;
        self.variants().try_for_each(|variant| {
            self.excludes(variant)
                .try_for_each(|excluded| exclude(f, 2, excluded, Some(conf(variant.name))))
        })
    }
}

impl Display for IvyDescriptor<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let coordinates = self.publication.coordinates();
        let classified = artifacts(self.build, self.publication, &self.tasks)
            .any(|(_, published)| published.key().3.is_some())
            || self
                .dependencies
                .iter()
                .any(|dependency| dependency.artifact.is_some_and(|(_, classifier)| classifier.is_some()));
        f.write_str(XML_DECLARATION)?;
        start(f, 0, IVY_MODULE)?;
        attribute(f, "version", IVY_MODULE_VERSION)?;
        if classified {
            attribute(f, "xmlns:m", MAVEN_NAMESPACE)?;
        }
        close(
            f,
            (0, IVY_MODULE),
            Some(|f: &mut Formatter<'_>| {
                if self.marker {
                    GRADLE_METADATA_MARKER.iter().try_for_each(|line| comment(f, 1, line))?;
                }
                start(f, 1, "info")?;
                attribute(f, "organisation", coordinates.group)?;
                attribute(f, "module", coordinates.artifact)?;
                attribute(f, "revision", coordinates.version)?;
                attribute(f, "status", INTEGRATION_STATUS)?;
                attribute(f, "publication", Stamp::updated(self.published))?;
                end(f)?;
                start(f, 1, "configurations")?;
                let configured = !self.configurations.is_empty();
                close(
                    f,
                    (1, "configurations"),
                    configured.then_some(|f: &mut Formatter<'_>| self.write_configurations(f)),
                )?;
                start(f, 1, "publications")?;
                let published = artifacts(self.build, self.publication, &self.tasks).next().is_some();
                close(
                    f,
                    (1, "publications"),
                    published.then_some(|f: &mut Formatter<'_>| self.write_publications(f)),
                )?;
                start(f, 1, "dependencies")?;
                let depends = !self.dependencies.is_empty()
                    || self.variants().any(|variant| self.excludes(variant).next().is_some());
                close(
                    f,
                    (1, "dependencies"),
                    depends.then_some(|f: &mut Formatter<'_>| self.write_dependencies(f)),
                )
            }),
        )?;
        f.write_str("\n")
    }
}
