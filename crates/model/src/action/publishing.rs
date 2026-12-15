use super::{FilePattern, PublicationId, RepositoryId, TaskId, TaskType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Publish {
    pub publication: PublicationId,
    pub descriptor: TaskId,
    pub metadata: Option<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishingAction {
    GenerateMavenPom(PublicationId, FilePattern),
    GenerateIvyDescriptor(PublicationId, FilePattern),
    GenerateModuleMetadata(PublicationId, FilePattern),
    PublishToMavenLocal(Publish),
    PublishToMavenRepository(Publish, RepositoryId),
    PublishToIvyRepository(Publish, RepositoryId),
    Sign(Publish),
}

impl PublishingAction {
    pub(crate) const fn output(&self) -> Option<&FilePattern> {
        match self {
            Self::GenerateMavenPom(_, output)
            | Self::GenerateIvyDescriptor(_, output)
            | Self::GenerateModuleMetadata(_, output) => Some(output),
            Self::PublishToMavenLocal(_)
            | Self::PublishToMavenRepository(..)
            | Self::PublishToIvyRepository(..)
            | Self::Sign(_) => None,
        }
    }

    pub(crate) const fn is_untracked(&self) -> bool {
        matches!(self, Self::GenerateIvyDescriptor(..) | Self::GenerateModuleMetadata(..))
    }
}

impl From<&PublishingAction> for TaskType {
    fn from(action: &PublishingAction) -> Self {
        match action {
            PublishingAction::GenerateMavenPom(..) => Self::GenerateMavenPom,
            PublishingAction::GenerateIvyDescriptor(..) => Self::GenerateIvyDescriptor,
            PublishingAction::GenerateModuleMetadata(..) => Self::GenerateModuleMetadata,
            PublishingAction::PublishToMavenLocal(_) => Self::PublishToMavenLocal,
            PublishingAction::PublishToMavenRepository(..) => Self::PublishToMavenRepository,
            PublishingAction::PublishToIvyRepository(..) => Self::PublishToIvyRepository,
            PublishingAction::Sign(_) => Self::Sign,
        }
    }
}
