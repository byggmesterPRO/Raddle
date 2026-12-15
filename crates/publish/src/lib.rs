mod component;
mod config;
mod error;
mod ivy;
mod ivy_artifact;
mod ivy_repository;
mod json;
mod metadata;
mod module;
mod pom;
mod repository;
mod sign;
mod validate;
mod xml;

use std::{
    fmt::Display,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
};

use raddle_deps::Checksum;
use raddle_model::{Build, PublicationId, PublishingAction, PublishingRepository, RepositoryRoot};

use config::MAVEN_LOCAL;
use error::Failure;
use ivy::IvyDescriptor;
use json::Module;
use repository::Target;

pub use error::PublishError;
pub use pom::Pom;

pub fn pom(build: &Build, publication: PublicationId) -> Result<Pom<'_>, PublishError> {
    Pom::new(build, publication).map_err(PublishError::from)
}

pub fn run(build: &Build, (dir, task): (&Path, impl Display), action: &PublishingAction) -> Result<(), PublishError> {
    let publications = build.publications();
    let (publish, destination) = match action {
        PublishingAction::GenerateMavenPom(id, path) => return generate(&dir.join(path.as_ref()), pom(build, *id)?),
        PublishingAction::GenerateIvyDescriptor(id, path) => {
            return generate(&dir.join(path.as_ref()), IvyDescriptor::new(build, *id)?);
        }
        PublishingAction::GenerateModuleMetadata(id, path) => {
            let module = Module::new(build, *id)?;
            return Ok(write(&dir.join(path.as_ref()), |out| module.write(out))?);
        }
        PublishingAction::Sign(publish) => return sign::sign(build, dir, publish, task),
        PublishingAction::PublishToMavenLocal(publish) => (publish, None),
        PublishingAction::PublishToMavenRepository(publish, target)
        | PublishingAction::PublishToIvyRepository(publish, target) => {
            (publish, Some(publications.repository(*target)))
        }
    };
    let publication = publications.get(publish.publication);
    let name = destination.map_or(MAVEN_LOCAL, PublishingRepository::name);
    let maven = |target| repository::deploy(build, publish, publication, target);
    let deployed = match destination.map(PublishingRepository::root) {
        Some(RepositoryRoot::Ivy(ivy)) => ivy_repository::deploy(build, publish, publication, (ivy, name)),
        Some(RepositoryRoot::Directory(dir)) => maven((Target::Remote, Some(dir.as_path()))),
        Some(RepositoryRoot::MavenLocal) => maven((Target::Remote, None)),
        None => maven((Target::Local, None)),
    };
    deployed.map_err(|cause| PublishError::Publish {
        publication: publication.name().to_owned(),
        repository: name.to_owned(),
        cause,
    })
}

fn generate(path: &Path, content: impl Display) -> Result<(), PublishError> {
    Ok(write(path, |out| write!(out, "{content}"))?)
}

fn write(path: &Path, content: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> Result<(), Failure> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| File::create(path))
        .and_then(|file| {
            let mut out = BufWriter::new(file);
            content(&mut out)?;
            out.flush()
        })
        .map_err(|source| Failure::Write {
            path: path.to_path_buf(),
            source,
        })
}

fn put(
    path: &Path,
    checksums: &[Checksum],
    content: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> Result<(), Failure> {
    write(path, content)?;
    if checksums.is_empty() {
        return Ok(());
    }
    let digests = Checksum::digests(path, checksums.iter().copied()).map_err(|source| Failure::Read {
        path: path.to_path_buf(),
        source,
    })?;
    checksums.iter().try_for_each(|&kind| {
        digests(kind).map_or(Ok(()), |digest| {
            write(&path.with_added_extension(kind.name()), |out| write!(out, "{digest}"))
        })
    })
}
