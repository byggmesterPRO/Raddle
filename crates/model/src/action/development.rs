use super::{FilePattern, FileSource};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Descriptor {
    pub id: String,
    pub implementation_class: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Development {
    Descriptors(Vec<Descriptor>, FilePattern),
    Metadata(Vec<FileSource>, FilePattern),
}

impl Development {
    pub(crate) fn classpath(&self) -> &[FileSource] {
        match self {
            Self::Descriptors(..) => &[],
            Self::Metadata(classpath, _) => classpath,
        }
    }

    pub(crate) fn descriptors(&self) -> &[Descriptor] {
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
