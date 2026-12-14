use std::{
    fmt::{self, Display, Formatter},
    path::Path,
};

use raddle_model::{Build, Publication, TaskId};

use super::{
    component::{self, Artifact},
    xml::{attribute, end, start},
};

pub type Key<'k> = (&'k str, &'k str, &'k str, Option<&'k str>);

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

    pub fn key(&self) -> Key<'a> {
        let classifier = self.artifact.classifier.filter(|classifier| !classifier.is_empty());
        (self.name, self.artifact.extension, self.kind, classifier)
    }

    pub fn file(&self) -> &Path {
        &self.artifact.file
    }

    pub fn write(&self, f: &mut Formatter<'_>, conf: impl Display) -> fmt::Result {
        let (name, extension, kind, classifier) = self.key();
        start(f, 2, "artifact")?;
        attribute(f, "name", name)?;
        attribute(f, "type", kind)?;
        attribute(f, "ext", extension)?;
        attribute(f, "conf", conf)?;
        classifier.map_or(Ok(()), |classifier| attribute(f, "m:classifier", classifier))?;
        end(f)
    }
}

pub fn artifacts<'a>(
    build: &'a Build,
    publication: &'a Publication,
    tasks: &[TaskId],
) -> impl Iterator<Item = (TaskId, IvyArtifact<'a>)> {
    let name = publication.coordinates().artifact;
    tasks.iter().flat_map(move |&task| {
        component::task_artifacts(build, task)
            .map(move |artifact| (task, IvyArtifact::new(name, artifact.extension, artifact)))
    })
}
