use std::path;

use itertools::Itertools;
use raddle_copy::{Installation, Kind, Permissions, Spec};
use serde::Deserialize;

use super::{
    Action, FileNotation, FilePattern, FileSource, Implementation, MissingValue, Resolve, TaskFile, TaskProperty,
    TaskType, Unresolved,
    config::{DESTINATION_SEPARATOR, JAR_EXTENSION, TAR_EXTENSION, ZIP_EXTENSION},
};

#[derive(Debug, Deserialize)]
#[serde(from = "String")]
enum Destination {
    Path(String),
    ArchiveName,
}

impl From<String> for Destination {
    fn from(path: String) -> Self {
        Self::Path(path)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SpecFile {
    into: Option<Destination>,
    #[serde(default)]
    from: Vec<FileNotation<String>>,
    #[serde(default)]
    with: Vec<SpecFile>,
    file_permissions: Option<Permissions>,
    dir_permissions: Option<Permissions>,
}

impl SpecFile {
    pub(super) fn new(
        into: Option<&str>,
        from: Vec<FileNotation<String>>,
        with: Vec<Self>,
        file_permissions: Option<Permissions>,
    ) -> Self {
        Self {
            into: into.map(|into| Destination::Path(into.to_owned())),
            from,
            with,
            file_permissions,
            dir_permissions: None,
        }
    }

    pub(super) fn archived(contents: Self) -> Self {
        Self {
            into: Some(Destination::ArchiveName),
            with: vec![contents],
            ..Self::default()
        }
    }
}

pub struct Copying {
    from: Option<Vec<FileNotation<String>>>,
    into: Option<String>,
    with: Option<Vec<SpecFile>>,
    file_permissions: Option<Permissions>,
    dir_permissions: Option<Permissions>,
    archive: Option<String>,
    archive_base_name: Option<String>,
    archive_classifier: Option<String>,
    installation: Option<Installation>,
}

impl TaskFile {
    pub(super) const fn copying(&mut self) -> Copying {
        Copying {
            from: self.from.take(),
            into: self.into.take(),
            with: self.with.take(),
            file_permissions: self.file_permissions.take(),
            dir_permissions: self.dir_permissions.take(),
            archive: self.archive.take(),
            archive_base_name: self.archive_base_name.take(),
            archive_classifier: self.archive_classifier.take(),
            installation: self.installation.take(),
        }
    }
}

impl Copying {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::From, self.from.is_some()),
            (TaskProperty::Into, self.into.is_some()),
            (TaskProperty::With, self.with.is_some()),
            (TaskProperty::FilePermissions, self.file_permissions.is_some()),
            (TaskProperty::DirPermissions, self.dir_permissions.is_some()),
            (TaskProperty::Archive, self.archive.is_some()),
            (TaskProperty::ArchiveBaseName, self.archive_base_name.is_some()),
            (TaskProperty::ArchiveClassifier, self.archive_classifier.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    pub fn implementation(self, kind: Kind, resolver: &impl Resolve) -> Result<Implementation, Unresolved> {
        let Self {
            from,
            into,
            with,
            file_permissions,
            dir_permissions,
            archive,
            archive_base_name,
            archive_classifier,
            installation,
        } = self;
        let extension = match kind {
            Kind::Copy | Kind::Sync(_) => None,
            Kind::Zip => Some(ZIP_EXTENSION),
            Kind::Tar => Some(TAR_EXTENSION),
            Kind::Jar(_) => Some(JAR_EXTENSION),
        };
        let (destination, root, property) = match extension {
            None => (into, None, TaskProperty::Into),
            Some(extension) => (
                archive.or_else(|| {
                    resolver.archive(archive_base_name.as_deref(), (extension, archive_classifier.as_deref()))
                }),
                into,
                TaskProperty::Archive,
            ),
        };
        let root = SpecFile {
            into: root.map(Destination::Path),
            from: from.unwrap_or_default(),
            with: with.unwrap_or_default(),
            file_permissions,
            dir_permissions,
        };
        let name = destination.as_deref().map_or_default(|archive| archive_name(archive, extension));
        let (from, specs) = flatten(root, name, resolver)?;
        let kind = match kind {
            Kind::Sync(_) => Kind::Sync(installation),
            Kind::Jar(_) => Kind::Jar(archive_classifier),
            kind @ (Kind::Copy | Kind::Zip | Kind::Tar) => kind,
        };
        Ok(match destination {
            None => Implementation::Invalid(MissingValue::new(TaskType::from(&kind), property)),
            Some(destination) => Implementation::Action(Action::Copy {
                from,
                specs,
                into: FilePattern::path(destination),
                kind,
            }),
        })
    }
}

fn flatten(root: SpecFile, archive_name: &str, resolver: &impl Resolve) -> Result<(Vec<FileSource>, Vec<Spec>), Unresolved> {
    let (mut from, mut specs) = (Vec::new(), Vec::<Spec>::new());
    let mut pending = vec![(None, root)];
    while let Some((parent, spec)) = pending.pop() {
        let SpecFile {
            into,
            from: sources,
            with,
            file_permissions,
            dir_permissions,
        } = spec;
        let (path, (file, directory)) = parent.map_or(("", (None, None)), |parent: usize| {
            (specs[parent].destination(), specs[parent].permissions())
        });
        let path = joined(
            path,
            into.as_ref().map(|into| match into {
                Destination::Path(path) => path.as_str(),
                Destination::ArchiveName => archive_name,
            }),
        );
        pending.extend(with.into_iter().rev().map(|child| (Some(specs.len()), child)));
        specs.push(Spec::new(
            sources.len(),
            path,
            (file_permissions.or(file), dir_permissions.or(directory)),
        ));
        sources
            .into_iter()
            .try_for_each(|notation| notation.source(FilePattern::path, resolver).map(|source| from.push(source)))?;
    }
    Ok((from, specs))
}

fn joined(parent: &str, into: Option<&str>) -> String {
    let Some(into) = into else {
        return parent.to_owned();
    };
    let parent = if into.starts_with(path::is_separator) { "" } else { parent };
    parent
        .split(path::is_separator)
        .chain(into.split(path::is_separator))
        .filter(|segment| !segment.is_empty())
        .join(DESTINATION_SEPARATOR)
}

fn archive_name<'a>(archive: &'a str, extension: Option<&str>) -> &'a str {
    let name = archive.rsplit(path::is_separator).next().unwrap_or(archive);
    extension
        .and_then(|extension| name.strip_suffix(extension)?.strip_suffix('.'))
        .unwrap_or(name)
}
