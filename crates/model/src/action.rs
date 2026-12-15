mod command;
mod development;
mod publishing;

use std::{
    hash::{Hash, Hasher},
    slice,
};

use enum_map::Enum;
use raddle_copy::{Contents, Descriptor, Kind};
use strum::EnumCount;

pub use command::Command;
pub use development::{Development, PluginDescriptor};
pub use publishing::{Publish, PublishingAction};

use super::{
    Compile, FilePattern, FileSource, Javadoc, Launch, PublicationId, RepositoryId, StartScripts, TaskId, Test,
    config::UNDERSTOOD_STRUCTURES, name::TaskType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum, EnumCount)]
pub enum Role {
    Destroyer,
    Producer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub contents: Contents<FileSource>,
    pub into: FilePattern,
    pub kind: Kind,
    pub classifier: Option<String>,
    pub installation: Option<TaskId>,
    pub descriptor: Option<Descriptor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Exec(Command),
    Clean(TaskId),
    Delete(Vec<FilePattern>),
    Copy(Copied),
    JavaCompile(Compile),
    Javadoc(Javadoc),
    JavaExec(Launch, Vec<String>),
    CreateStartScripts(StartScripts),
    Test(Test),
    Publishing(PublishingAction),
    PluginDevelopment(Development),
}

impl Action {
    pub(crate) fn sources(&self) -> &[FileSource] {
        self.files().0
    }

    pub(crate) fn inputs(&self) -> impl Iterator<Item = &FileSource> + Clone {
        let (_, classpath, processors) = self.files();
        classpath.iter().chain(processors)
    }

    fn files(&self) -> (&[FileSource], &[FileSource], &[FileSource]) {
        match self {
            Self::Copy(copied) => {
                let files = copied.contents.as_ref();
                if matches!(copied.kind, Kind::Jar | Kind::War | Kind::Ear) {
                    (&[], files, &[])
                } else {
                    (files, &[], &[])
                }
            }
            Self::JavaCompile(compile) => (&compile.source, compile.paths().0, compile.paths().1),
            Self::Javadoc(javadoc) => (&javadoc.source, &javadoc.classpath, &[]),
            Self::JavaExec(launch, _) | Self::CreateStartScripts(StartScripts { launch, .. }) => {
                (&[], &launch.classpath, &[])
            }
            Self::Test(test) => (test.classes(), test.classpath(), &[]),
            Self::PluginDevelopment(development) => (&[], development.classpath(), &[]),
            Self::Exec(_) | Self::Clean(_) | Self::Delete(_) | Self::Publishing(_) => (&[], &[], &[]),
        }
    }

    pub(crate) fn outputs(&self) -> &[FilePattern] {
        match self {
            Self::Test(test) => test.reports(),
            Self::Copy(Copied { into: output, .. })
            | Self::JavaCompile(Compile {
                destination: output, ..
            })
            | Self::Javadoc(Javadoc {
                destination: output, ..
            })
            | Self::CreateStartScripts(StartScripts { output, .. }) => slice::from_ref(output),
            Self::Publishing(action) => action.output().map_or_default(slice::from_ref),
            Self::PluginDevelopment(development) => slice::from_ref(development.output()),
            Self::Exec(_) | Self::Clean(_) | Self::Delete(_) | Self::JavaExec(..) => &[],
        }
    }

    pub(crate) fn destroys(&self) -> &[FilePattern] {
        let Self::Delete(paths) = self else { return &[] };
        paths
    }

    #[must_use]
    pub fn classifier(&self) -> Option<&str> {
        let Self::Copy(copied) = self else { return None };
        copied.classifier.as_deref()
    }

    #[must_use]
    pub const fn can_be_up_to_date(&self) -> bool {
        !matches!(self, Self::Publishing(action) if action.is_untracked())
    }

    #[must_use]
    pub fn caching_disabled(&self) -> &'static str {
        match TaskType::from(self) {
            TaskType::DefaultTask | TaskType::JavaCompile | TaskType::Javadoc | TaskType::Test => {
                "Caching has not been enabled for the task"
            }
            TaskType::Exec | TaskType::JavaExec => "Gradle would require more information to cache this task",
            TaskType::Delete => "Deletion cannot be cached",
            TaskType::GenerateModuleMetadata => "Not made cacheable, yet",
            TaskType::GenerateIvyDescriptor => UNDERSTOOD_STRUCTURES,
            TaskType::Copy
            | TaskType::Sync
            | TaskType::Zip
            | TaskType::Tar
            | TaskType::Jar
            | TaskType::War
            | TaskType::Ear
            | TaskType::CreateStartScripts
            | TaskType::GeneratePluginDescriptors
            | TaskType::PluginUnderTestMetadata
            | TaskType::GenerateMavenPom
            | TaskType::PublishToMavenRepository
            | TaskType::PublishToMavenLocal
            | TaskType::PublishToIvyRepository
            | TaskType::Sign => "Not worth caching",
        }
    }
}

impl Hash for Action {
    fn hash<H: Hasher>(&self, state: &mut H) {
        words(state, [TaskType::from(self).type_name().0]);
        match self {
            Self::Exec(command) => command.hash(state),
            Self::Clean(_) => {}
            Self::Publishing(action) => words(state, action.output()),
            Self::PluginDevelopment(development) => {
                sources(state, development.classpath());
                development.descriptors().hash(state);
                words(state, [development.output()]);
            }
            Self::Delete(paths) => words(state, paths),
            Self::Copy(copy) => copied(state, copy),
            Self::JavaCompile(compile) => {
                sources(state, &compile.source);
                sources(state, &compile.inputs.0);
                words(
                    state,
                    [
                        Some(compile.destination.as_ref()),
                        compile.headers.as_deref(),
                        compile.generated.as_deref(),
                    ]
                    .map(Option::unwrap_or_default),
                );
                words(state, &compile.arguments);
                (compile.inputs.1, compile.release, compile.infer_module_path).hash(state);
                (compile.compatibility, &compile.module_version).hash(state);
            }
            Self::Javadoc(javadoc) => {
                sources(state, &javadoc.source);
                sources(state, &javadoc.classpath);
                words(state, [&javadoc.destination]);
                (&javadoc.title, javadoc.infer_module_path).hash(state);
            }
            Self::JavaExec(launch, args) => {
                launched(state, launch);
                words(state, args);
            }
            Self::CreateStartScripts(start) => {
                launched(state, &start.launch);
                words(state, [&start.application_name, &start.executable_dir]);
                words(state, [&start.output]);
            }
            Self::Test(test) => {
                [test.classes(), test.classpath()]
                    .iter()
                    .for_each(|files| sources(state, files));
                (test.filter(), test.framework(), test.ignores_failures()).hash(state);
            }
        }
    }
}

fn copied(state: &mut impl Hasher, copy: &Copied) {
    let specs = copy.contents.specs();
    state.write(&u64::try_from(specs.len()).unwrap_or(u64::MAX).to_le_bytes());
    specs.for_each(|(spec, from)| {
        sources(state, from);
        words(state, [spec.destination()]);
        let (file, directory) = spec.permissions();
        [file, directory]
            .map(|permissions| permissions.map_or(u64::MAX, |permissions| u64::from(permissions.mode())))
            .iter()
            .for_each(|mode| state.write(&mode.to_le_bytes()));
        let (selected, renamed) = spec.select().encoded();
        state.write_u8(selected);
        words(state, renamed);
    });
    words(state, [&copy.into]);
    state.write_u8(u8::from(copy.descriptor.is_some()));
    copy.descriptor.iter().for_each(|descriptor| descriptor.hash(state));
}

fn launched(state: &mut impl Hasher, launch: &Launch) {
    sources(state, &launch.classpath);
    launch.main_module.hash(state);
    words(state, &launch.jvm_args);
}

fn sources(state: &mut impl Hasher, sources: &[FileSource]) {
    state.write(&u64::try_from(sources.len()).unwrap_or(u64::MAX).to_le_bytes());
    sources.iter().for_each(|source| match source {
        FileSource::Pattern(pattern) => {
            state.write_u8(0);
            words(state, [pattern]);
        }
        FileSource::Outputs(_) => state.write_u8(1),
        FileSource::Configuration(..) => state.write_u8(2),
    });
}

fn words<W: AsRef<str>>(state: &mut impl Hasher, words: impl IntoIterator<Item = W, IntoIter: ExactSizeIterator>) {
    let words = words.into_iter();
    state.write(&u64::try_from(words.len()).unwrap_or(u64::MAX).to_le_bytes());
    words.for_each(|word| {
        let word = word.as_ref();
        state.write(&u64::try_from(word.len()).unwrap_or(u64::MAX).to_le_bytes());
        state.write(word.as_bytes());
    });
}

impl From<&Action> for TaskType {
    fn from(action: &Action) -> Self {
        match action {
            Action::Exec(_) => Self::Exec,
            Action::Clean(_) | Action::Delete(_) => Self::Delete,
            Action::Copy(copied) => copied.kind.into(),
            Action::JavaCompile(_) => Self::JavaCompile,
            Action::Javadoc(_) => Self::Javadoc,
            Action::JavaExec(..) => Self::JavaExec,
            Action::CreateStartScripts(_) => Self::CreateStartScripts,
            Action::Test(_) => Self::Test,
            Action::Publishing(action) => action.into(),
            Action::PluginDevelopment(development) => development.into(),
        }
    }
}
