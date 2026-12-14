use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
    time::SystemTime,
};

use raddle_deps::maven_local;
use raddle_model::{Build, Publication, Publish};
use roxmltree::Document;

use super::{
    component::{self, Artifact, FileName},
    config::{
        CHECKSUMS, GROUP_SEPARATOR, LOCAL_METADATA_FILE, METADATA_FILE, MODULE_EXTENSION, POM_EXTENSION,
        SIGNATURE_EXTENSION, SNAPSHOT, VERSION_SEPARATOR,
    },
    error::Failure,
    metadata::{self, Metadata, Published, Snapshot, Stamp},
    put, validate,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Local,
    Remote,
}

impl Target {
    const fn metadata(self) -> &'static str {
        match self {
            Self::Local => LOCAL_METADATA_FILE,
            Self::Remote => METADATA_FILE,
        }
    }

    fn put(self, path: &Path, content: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> Result<(), Failure> {
        let checksums: &[_] = match self {
            Self::Local => &[],
            Self::Remote => &CHECKSUMS,
        };
        put(path, checksums, content)
    }

    fn snapshot(self, directory: &Path) -> Result<Snapshot, Failure> {
        if self == Self::Local {
            return Ok(Snapshot::Local);
        }
        let path = directory.join(self.metadata());
        let text = existing(&path)?;
        let build = parse(&path, text.as_deref())?
            .as_ref()
            .and_then(metadata::versioning)
            .and_then(metadata::build_number)
            .filter(|number| *number > 0)
            .map_or(1, |number| number + 1);
        Ok(Snapshot::Remote { build })
    }
}

pub fn published<'b>(
    build: &'b Build,
    publish: &Publish,
    publication: &'b Publication,
) -> Result<Vec<Artifact<'b>>, Failure> {
    let mut artifacts = component::component_artifacts(build, publication);
    artifacts.extend(component::generated(build, publish.descriptor, POM_EXTENSION));
    artifacts.extend(
        publish
            .metadata
            .into_iter()
            .flat_map(|task| component::generated(build, task, MODULE_EXTENSION)),
    );
    validate::publication(publication.name(), &publication.coordinates(), artifacts)
}

pub fn deploy(
    build: &Build,
    publish: &Publish,
    publication: &Publication,
    (target, directory): (Target, Option<&Path>),
) -> Result<(), Failure> {
    let coordinates = publication.coordinates();
    let artifacts = published(build, publish, publication)?;
    let (main, pom) = (
        component::main_artifact(&artifacts),
        component::component_artifacts(build, publication).len(),
    );
    let root = match directory {
        Some(dir) => Cow::Borrowed(dir),
        None => Cow::Owned(maven_local(build).map_err(Failure::MavenLocal)?),
    };
    let mut module = root.into_owned();
    coordinates
        .group
        .split(GROUP_SEPARATOR)
        .for_each(|segment| module.push(segment));
    module.push(coordinates.artifact);
    let directory = module.join(coordinates.version);
    let updated = SystemTime::now();
    let snapshot = component::is_snapshot(coordinates.version)
        .then(|| target.snapshot(&directory))
        .transpose()?;
    let value = match snapshot {
        Some(Snapshot::Remote { build }) => Cow::Owned(coordinates.version.replace(
            SNAPSHOT,
            &format!("{}{VERSION_SEPARATOR}{build}", Stamp::snapshot(updated)),
        )),
        Some(Snapshot::Local) | None => Cow::Borrowed(coordinates.version),
    };
    let others = (0..artifacts.len()).filter(|&index| Some(index) != main && index != pom);
    main.into_iter()
        .chain([pom])
        .chain(others)
        .filter_map(|index| artifacts.get(index))
        .try_for_each(|artifact| {
            let mut source = File::open(&artifact.file).map_err(|source| Failure::Read {
                path: artifact.file.as_path().to_path_buf(),
                source,
            })?;
            let name = FileName {
                artifact: coordinates.artifact,
                version: &value,
                classifier: artifact.classifier,
                extension: artifact.extension,
            };
            let path = directory.join(name.to_string());
            target.put(&path, |out| io::copy(&mut source, out).map(drop))?;
            let signature = artifact.file.with_added_extension(SIGNATURE_EXTENSION);
            if publication.signing().is_none() || !signature.is_file() {
                return Ok(());
            }
            let mut signed = File::open(&signature).map_err(|source| Failure::Read {
                path: signature,
                source,
            })?;
            put(&path.with_added_extension(SIGNATURE_EXTENSION), &[], |out| {
                io::copy(&mut signed, out).map(drop)
            })
        })?;
    let record = |path: &Path, existing, published| {
        let metadata = Metadata {
            group: coordinates.group,
            artifact: coordinates.artifact,
            version: coordinates.version,
            updated,
            existing,
            release: snapshot.is_none(),
            published,
        };
        target.put(path, |out| write!(out, "{metadata}"))
    };
    if let Some(snapshot) = snapshot {
        let published = Published {
            snapshot,
            value: &value,
            artifacts: &artifacts,
        };
        record(&directory.join(target.metadata()), None, Some(published))?;
    }
    let path = module.join(target.metadata());
    let text = existing(&path)?;
    let document = parse(&path, text.as_deref())?;
    record(&path, document.as_ref().and_then(metadata::versioning), None)
}

fn existing(path: &Path) -> Result<Option<String>, Failure> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Failure::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn parse<'t>(path: &Path, text: Option<&'t str>) -> Result<Option<Document<'t>>, Failure> {
    text.map(Document::parse).transpose().map_err(|error| Failure::Read {
        path: path.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidData, error),
    })
}
