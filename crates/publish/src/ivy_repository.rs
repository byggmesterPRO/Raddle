use std::{
    fmt::{self, Display, Formatter},
    fs::File,
    io, iter,
};

use raddle_deps::{IvyTokens, ivy_destination};
use raddle_model::{Build, Coordinates, IvyRepository, Publication, Publish, TaskId};

use super::{
    component::{self, Artifact, FileName},
    config::{IVY_CHECKSUMS, IVY_DESCRIPTOR, IVY_EXTENSION, MODULE_EXTENSION, MODULE_TYPE, NULL},
    error::{Failure, Field, Reason},
    put,
    validate::{file_name, not_empty},
    xml::{attribute, end, start},
};

type Key<'k> = (&'k str, &'k str, &'k str, Option<&'k str>);

#[derive(Debug)]
pub struct IvyArtifact<'a> {
    name: &'a str,
    kind: &'a str,
    artifact: Artifact<'a>,
}

impl<'a> IvyArtifact<'a> {
    pub const fn new(name: &'a str, kind: &'a str, artifact: Artifact<'a>) -> Self {
        Self { name, kind, artifact }
    }

    pub fn classifier(&self) -> Option<&'a str> {
        self.artifact.classifier.filter(|classifier| !classifier.is_empty())
    }

    fn key(&self) -> Key<'a> {
        (self.name, self.artifact.extension, self.kind, self.classifier())
    }

    pub fn write(&self, f: &mut Formatter<'_>, conf: impl Display) -> fmt::Result {
        start(f, 2, "artifact")?;
        attribute(f, "name", self.name)?;
        attribute(f, "type", self.kind)?;
        attribute(f, "ext", self.artifact.extension)?;
        attribute(f, "conf", conf)?;
        self.classifier()
            .map_or(Ok(()), |classifier| attribute(f, "m:classifier", classifier))?;
        end(f)
    }

    pub fn check(&self) -> Result<(), Reason> {
        not_empty(Field::ArtifactName, self.name)
            .and_then(|()| file_name(Field::ArtifactName, self.name))
            .and_then(|()| not_empty(Field::ArtifactType, self.kind))
            .and_then(|()| file_name(Field::ArtifactType, self.kind))
            .and_then(|()| file_name(Field::Extension, self.artifact.extension))
            .and_then(|()| {
                self.classifier()
                    .map_or(Ok(()), |classifier| file_name(Field::Classifier, classifier))
            })?;
        if self.artifact.file.is_dir() {
            return Err(Reason::Directory(self.artifact.file.as_path().to_path_buf()));
        }
        Ok(())
    }

    pub fn upload(
        &self,
        (repository, name): (&IvyRepository, &str),
        coordinates: &Coordinates<'_>,
    ) -> Result<(), Failure> {
        let tokens = IvyTokens {
            organisation: coordinates.group,
            module: coordinates.artifact,
            revision: Some(coordinates.version),
            artifact: self.name,
            kind: self.kind,
            ext: self.artifact.extension,
            classifier: self.classifier(),
        };
        let path = ivy_destination(repository, &tokens).ok_or_else(|| Failure::Unpatterned {
            artifact: format!(
                "{} ({coordinates})",
                FileName {
                    artifact: self.name,
                    version: coordinates.version,
                    classifier: self.classifier(),
                    extension: self.artifact.extension,
                }
            ),
            repository: name.to_owned(),
        })?;
        let mut source = File::open(&self.artifact.file).map_err(|source| Failure::Read {
            path: self.artifact.file.as_path().to_path_buf(),
            source,
        })?;
        put(&path, &IVY_CHECKSUMS, |out| io::copy(&mut source, out).map(drop))
    }
}

pub fn artifacts<'a>(
    build: &'a Build,
    publication: &'a Publication,
) -> impl Iterator<Item = (TaskId, IvyArtifact<'a>)> {
    let name = publication.coordinates().artifact;
    component::component_tasks(build, publication)
        .into_iter()
        .flat_map(move |task| {
            component::task_artifacts(build, task)
                .map(move |artifact| (task, IvyArtifact::new(name, artifact.extension, artifact)))
        })
}

fn duplicate(artifacts: &[IvyArtifact<'_>]) -> Option<Reason> {
    let descriptor = (IVY_DESCRIPTOR, IVY_EXTENSION, IVY_EXTENSION, None);
    artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| (&artifacts[..index], artifact.key()))
        .chain(iter::once((artifacts, descriptor)))
        .find(|(verified, key)| verified.iter().any(|known| known.key() == *key))
        .map(|(_, (name, extension, kind, classifier))| {
            Reason::Duplicate(format!(
                "name, extension, type and classifier ('{name}', {extension}', '{kind}', '{}')",
                classifier.unwrap_or(NULL)
            ))
        })
}

pub fn deploy(
    build: &Build,
    publish: &Publish,
    publication: &Publication,
    repository: (&IvyRepository, &str),
) -> Result<(), Failure> {
    let coordinates = publication.coordinates();
    let descriptor = component::generated(build, publish.descriptor, IVY_EXTENSION)
        .map(|artifact| IvyArtifact::new(IVY_DESCRIPTOR, IVY_DESCRIPTOR, artifact));
    let metadata = publish
        .metadata
        .into_iter()
        .flat_map(|task| component::generated(build, task, MODULE_EXTENSION))
        .map(|artifact| IvyArtifact::new(coordinates.artifact, MODULE_TYPE, artifact));
    let published = artifacts(build, publication)
        .map(|(_, artifact)| artifact)
        .chain(descriptor)
        .chain(metadata)
        .collect::<Vec<_>>();
    [
        (Field::Organisation, coordinates.group),
        (Field::ModuleName, coordinates.artifact),
        (Field::Revision, coordinates.version),
    ]
    .into_iter()
    .try_for_each(|(field, value)| not_empty(field, value).and_then(|()| file_name(field, value)))
    .and_then(|()| published.iter().try_for_each(IvyArtifact::check))
    .and_then(|()| duplicate(&published).map_or(Ok(()), Err))
    .map_err(|reason| Failure::Invalid {
        publication: publication.name().to_owned(),
        reason,
    })?;
    published
        .iter()
        .try_for_each(|artifact| artifact.upload(repository, &coordinates))
}
