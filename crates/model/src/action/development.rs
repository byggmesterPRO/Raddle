use super::{FilePattern, FileSource, TaskType};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginDescriptor {
    id: String,
    implementation_class: String,
}

impl PluginDescriptor {
    pub(crate) const fn new(id: String, implementation_class: String) -> Self {
        Self {
            id,
            implementation_class,
        }
    }

    #[must_use]
    pub fn parts(&self) -> (&str, &str) {
        (&self.id, &self.implementation_class)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Development {
    Descriptors(Vec<PluginDescriptor>, FilePattern),
    Metadata(Vec<FileSource>, FilePattern),
}

impl Development {
    pub(crate) fn classpath(&self) -> &[FileSource] {
        match self {
            Self::Descriptors(..) => &[],
            Self::Metadata(classpath, _) => classpath,
        }
    }

    pub(crate) fn descriptors(&self) -> &[PluginDescriptor] {
        match self {
            Self::Descriptors(descriptors, _) => descriptors,
            Self::Metadata(..) => &[],
        }
    }

    pub(crate) const fn output(&self) -> &FilePattern {
        match self {
            Self::Descriptors(_, output) | Self::Metadata(_, output) => output,
        }
    }
}

impl From<&Development> for TaskType {
    fn from(development: &Development) -> Self {
        match development {
            Development::Descriptors(..) => Self::GeneratePluginDescriptors,
            Development::Metadata(..) => Self::PluginUnderTestMetadata,
        }
    }
}
