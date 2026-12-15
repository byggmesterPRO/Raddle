use std::path;

use itertools::Itertools;
use raddle_copy::{Contents, Descriptor, Kind, LIB_DIRECTORY, Permissions, Select, Spec};
use serde::Deserialize;

use super::{
    Action, Copied, FileNotation, FilePattern, FileSource, Implementation, MissingValue, Notations, Resolve, TaskFile,
    TaskProperty, TaskType, Unresolved,
    config::{
        DESTINATION_SEPARATOR, EAR_EXTENSION, JAR_EXTENSION, TAR_EXTENSION, WAR_EXTENSION, WEB_INF_DIRECTORY, WEB_XML,
        ZIP_EXTENSION,
    },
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
    with: Vec<Self>,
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

    pub(super) fn preceded(&mut self, source: FileNotation<String>) {
        self.from.insert(0, source);
    }

    pub(super) fn archived(contents: Self) -> Self {
        Self {
            into: Some(Destination::ArchiveName),
            with: vec![contents],
            ..Self::default()
        }
    }
}

type Sources = Option<Vec<FileNotation<String>>>;

pub struct Copying {
    from: Sources,
    into: Option<String>,
    with: Option<Vec<SpecFile>>,
    file_permissions: Option<Permissions>,
    dir_permissions: Option<Permissions>,
    archive: Option<String>,
    archive_base_name: Option<String>,
    archive_classifier: Option<String>,
    web_xml: Option<String>,
    lib: Option<SpecFile>,
    lib_dir_name: Option<String>,
    app_directory: Option<String>,
    generate_deployment_descriptor: Option<bool>,
    deployment_descriptor: Option<Descriptor>,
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
            web_xml: self.web_xml.take(),
            lib: self.lib.take(),
            lib_dir_name: self.lib_dir_name.take(),
            app_directory: self.app_directory.take(),
            generate_deployment_descriptor: self.generate_deployment_descriptor.take(),
            deployment_descriptor: self.deployment_descriptor.take(),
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
            (TaskProperty::WebXml, self.web_xml.is_some()),
            (TaskProperty::Lib, self.lib.is_some()),
            (TaskProperty::LibDirName, self.lib_dir_name.is_some()),
            (TaskProperty::AppDirectory, self.app_directory.is_some()),
            (
                TaskProperty::GenerateDeploymentDescriptor,
                self.generate_deployment_descriptor.is_some(),
            ),
            (TaskProperty::DeploymentDescriptor, self.deployment_descriptor.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    pub fn implementation(
        self,
        task_type: TaskType,
        classpath: Notations,
        resolver: &impl Resolve,
    ) -> Result<Option<Implementation>, Unresolved> {
        let Some(kind) = Kind::ALL.into_iter().find(|&kind| TaskType::from(kind) == task_type) else {
            return Ok(None);
        };
        let Self {
            from,
            into,
            with,
            file_permissions,
            dir_permissions,
            archive,
            archive_base_name,
            archive_classifier,
            web_xml,
            lib,
            lib_dir_name,
            app_directory: _,
            generate_deployment_descriptor,
            deployment_descriptor,
        } = self;
        let extension = match kind {
            Kind::Copy | Kind::Sync => None,
            Kind::Zip => Some(ZIP_EXTENSION),
            Kind::Tar => Some(TAR_EXTENSION),
            Kind::Jar => Some(JAR_EXTENSION),
            Kind::War => Some(WAR_EXTENSION),
            Kind::Ear => Some(EAR_EXTENSION),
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
        let name = destination
            .as_deref()
            .map_or_default(|archive| archive_name(archive, extension));
        let mut contents = Contents::new();
        let web_inf = |select| (WEB_INF_DIRECTORY.to_owned(), select);
        if kind == Kind::War {
            let classpath = classpath.into_iter().flatten();
            contents.push(
                web_inf(Select::Classpath),
                (None, None),
                classpath.map(|notation| notation.source(FilePattern::path, resolver)),
            )?;
            let web_xml = web_xml.map(|path| Ok::<_, Unresolved>(FileSource::Pattern(FilePattern::path(path))));
            contents.push(web_inf(Select::Renamed(WEB_XML)), (None, None), web_xml)?;
        }
        if let Some(lib) = lib {
            let directory = lib_dir_name.as_deref().filter(|name| !name.is_empty());
            let lib = SpecFile::new(Some(directory.unwrap_or(LIB_DIRECTORY)), Vec::new(), vec![lib], None);
            flatten(&mut contents, lib, name, resolver)?;
        }
        flatten(&mut contents, root, name, resolver)?;
        Ok(Some(match destination {
            None => Implementation::Invalid(MissingValue::new(task_type, property)),
            Some(destination) => Implementation::Action(Action::Copy(Copied {
                contents,
                into: FilePattern::path(destination),
                kind,
                classifier: archive_classifier,
                installation: resolver.installation().filter(|_| kind == Kind::Sync),
                descriptor: deployment_descriptor.filter(|_| generate_deployment_descriptor.unwrap_or(true)),
            })),
        }))
    }
}

fn flatten(
    contents: &mut Contents<FileSource>,
    root: SpecFile,
    archive_name: &str,
    resolver: &impl Resolve,
) -> Result<(), Unresolved> {
    let mut pending = vec![(None, root)];
    while let Some((parent, spec)) = pending.pop() {
        let SpecFile {
            into,
            from,
            with,
            file_permissions,
            dir_permissions,
        } = spec;
        let parent = parent.and_then(|parent| contents.spec(parent));
        let (file, directory) = parent.map_or((None, None), Spec::permissions);
        let into = into.as_ref().map(|into| match into {
            Destination::Path(path) => path.as_str(),
            Destination::ArchiveName => archive_name,
        });
        let path = joined(parent.map_or("", Spec::destination), into);
        let sources = from
            .into_iter()
            .map(|notation| notation.source(FilePattern::path, resolver));
        let index = contents.push(
            (path, Select::All),
            (file_permissions.or(file), dir_permissions.or(directory)),
            sources,
        )?;
        pending.extend(with.into_iter().rev().map(|child| (Some(index), child)));
    }
    Ok(())
}

fn joined(parent: &str, into: Option<&str>) -> String {
    let Some(into) = into else {
        return parent.to_owned();
    };
    let parent = if into.starts_with(path::is_separator) {
        ""
    } else {
        parent
    };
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
