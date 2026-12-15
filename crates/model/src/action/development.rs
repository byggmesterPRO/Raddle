use thiserror::Error;

use super::{
    FilePattern, FileSource, PublicationId,
    config::{DECORATED_IVY_PUBLICATION, MAVEN_PUBLICATION_TYPE, PLUGIN_MAVEN_PUBLICATION},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Descriptor {
    id: String,
    implementation_class: String,
}

impl Descriptor {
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

#[derive(Debug)]
pub struct Marker {
    plugin: PublicationId,
    name: Option<String>,
    description: Option<String>,
}

impl Marker {
    pub(crate) const fn new(plugin: PublicationId, name: Option<String>, description: Option<String>) -> Self {
        Self {
            plugin,
            name,
            description,
        }
    }

    #[must_use]
    pub fn parts(&self) -> (PublicationId, Option<&str>, Option<&str>) {
        (self.plugin, self.name.as_deref(), self.description.as_deref())
    }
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

#[derive(Debug, Error)]
pub enum DevelopmentError {
    #[error("Missing implementationClass for {0}")]
    MissingImplementationClass(String),
    #[error("Cannot add a Publication with name '{0}' as a Publication with that name already exists.")]
    DuplicatePublication(String),
    #[error(
        "The domain object '{PLUGIN_MAVEN_PUBLICATION}' ({DECORATED_IVY_PUBLICATION}) is not a subclass of the given type ({MAVEN_PUBLICATION_TYPE})."
    )]
    PluginPublicationType,
}
