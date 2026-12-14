use std::{fs::File, io, iter};

use raddle_deps::{IVY_DESCRIPTOR, IVY_EXTENSION, ivy_destination};
use raddle_model::{Build, Coordinates, IvyRepository, Publication, Publish};

use super::{
    component::{self, FileName},
    config::{IVY_CHECKSUMS, MODULE_EXTENSION, MODULE_TYPE, NULL},
    error::{Failure, Field, Reason},
    ivy_artifact::{self, IvyArtifact, Key},
    put,
    validate::{file_name, not_empty},
};

fn check(artifact: &IvyArtifact<'_>) -> Result<(), Reason> {
    let (name, extension, kind, classifier) = artifact.key();
    not_empty(Field::ArtifactName, name)
        .and_then(|()| file_name(Field::ArtifactName, name))
        .and_then(|()| not_empty(Field::ArtifactType, kind))
        .and_then(|()| file_name(Field::ArtifactType, kind))
        .and_then(|()| file_name(Field::Extension, extension))
        .and_then(|()| classifier.map_or(Ok(()), |classifier| file_name(Field::Classifier, classifier)))?;
    if artifact.file().is_dir() {
        return Err(Reason::Directory(artifact.file().to_path_buf()));
    }
    Ok(())
}

fn duplicate(artifacts: &[IvyArtifact<'_>]) -> Option<Reason> {
    let descriptor: Key<'_> = (IVY_DESCRIPTOR, IVY_EXTENSION, IVY_EXTENSION, None);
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

fn upload(
    artifact: &IvyArtifact<'_>,
    (repository, name): (&IvyRepository, &str),
    coordinates: &Coordinates<'_>,
) -> Result<(), Failure> {
    let (artifact_name, extension, kind, classifier) = artifact.key();
    let module = (coordinates.group, coordinates.artifact, coordinates.version);
    let path = ivy_destination(repository, module, (artifact_name, kind, extension, classifier)).ok_or_else(|| {
        let file = FileName {
            artifact: artifact_name,
            version: coordinates.version,
            classifier,
            extension,
        };
        Failure::Unpatterned {
            artifact: format!("{file} ({coordinates})"),
            repository: name.to_owned(),
        }
    })?;
    let mut source = File::open(artifact.file()).map_err(|source| Failure::Read {
        path: artifact.file().to_path_buf(),
        source,
    })?;
    put(&path, &IVY_CHECKSUMS, |out| io::copy(&mut source, out).map(drop))
}

pub fn deploy(
    build: &Build,
    publish: &Publish,
    publication: &Publication,
    repository: (&IvyRepository, &str),
) -> Result<(), Failure> {
    let coordinates = publication.coordinates();
    let tasks = component::component_tasks(build, publication);
    let descriptor = component::generated(build, publish.descriptor, IVY_EXTENSION)
        .map(|artifact| IvyArtifact::new(IVY_DESCRIPTOR, IVY_DESCRIPTOR, artifact));
    let metadata = publish
        .metadata
        .into_iter()
        .flat_map(|task| component::generated(build, task, MODULE_EXTENSION))
        .map(|artifact| IvyArtifact::new(coordinates.artifact, MODULE_TYPE, artifact));
    let published = ivy_artifact::artifacts(build, publication, &tasks)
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
    .and_then(|()| published.iter().try_for_each(check))
    .and_then(|()| duplicate(&published).map_or(Ok(()), Err))
    .map_err(|reason| Failure::Invalid {
        publication: publication.name().to_owned(),
        reason,
    })?;
    published
        .iter()
        .try_for_each(|artifact| upload(artifact, repository, &coordinates))
}
