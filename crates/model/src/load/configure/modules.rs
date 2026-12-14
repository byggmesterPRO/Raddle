use indexmap::IndexMap;
use typed_index_collections::TiVec;

use super::{
    AttributeSchema, AttributesSchemaFile, ComponentFile, ComponentRule, ConfigurationId, Content, Exclusive,
    ExclusiveFile, Failure, Locking, ModuleFile, ProjectId, Reference, ReferenceError, Replacement, Repository,
    ResolutionStrategy, Strategies, Transform, TransformFile, Unresolved, strategy,
};

pub struct ProjectFiles {
    pub repositories: Vec<Repository>,
    pub names: Vec<String>,
    pub modules: IndexMap<Reference, ModuleFile>,
    pub components: IndexMap<Reference, ComponentFile>,
    pub locking: Locking,
    pub schema: AttributesSchemaFile,
    pub transforms: Vec<TransformFile>,
    pub contents: Vec<Content>,
    pub exclusive: Vec<ExclusiveFile>,
}

pub type Located = ((Vec<Repository>, Vec<String>), ProjectModules);

pub struct ProjectModules {
    replacements: Vec<Replacement>,
    components: Vec<ComponentRule>,
    locking: Locking,
    schema: AttributeSchema,
    transforms: Vec<Transform>,
    content: (Vec<Content>, Vec<Exclusive>),
}

pub fn project_dependencies(declared: Vec<ProjectFiles>, jvm: &[bool]) -> Result<Vec<Located>, Failure> {
    declared
        .into_iter()
        .enumerate()
        .map(|(project, files)| {
            let failed = |error| (ProjectId::from(project), error);
            let replacements = strategy::replacements(files.modules).map_err(failed)?;
            let components = strategy::components(files.components).map_err(failed)?;
            let schema = files
                .schema
                .into_schema(jvm.get(project).copied().unwrap_or(false))
                .map_err(|attribute| {
                    failed(Unresolved {
                        span: attribute.span().into(),
                        reason: ReferenceError::Precedence(attribute.into_inner()),
                    })
                })?;
            let exclusive = files
                .exclusive
                .into_iter()
                .map(|file| file.resolved(&files.names))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|name| {
                    failed(Unresolved {
                        span: name.span().into(),
                        reason: ReferenceError::Repository(name.into_inner()),
                    })
                })?;
            Ok((
                (files.repositories, files.names),
                ProjectModules {
                    replacements,
                    components,
                    locking: files.locking,
                    schema,
                    transforms: files
                        .transforms
                        .into_iter()
                        .map(TransformFile::into_transform)
                        .collect(),
                    content: (files.contents, exclusive),
                },
            ))
        })
        .collect()
}

pub fn strategies_of(
    configurations: TiVec<ConfigurationId, ResolutionStrategy>,
    modules: Vec<ProjectModules>,
    jvm: &[bool],
) -> Strategies {
    let mut replacements = TiVec::<ProjectId, _>::new();
    let mut components = TiVec::<ProjectId, _>::new();
    let mut locking = TiVec::<ProjectId, _>::new();
    let mut schemas = TiVec::<ProjectId, _>::new();
    let mut transforms = TiVec::<ProjectId, _>::new();
    let mut contents = TiVec::<ProjectId, _>::new();
    modules.into_iter().for_each(|project| {
        schemas.push(project.schema);
        transforms.push(project.transforms);
        contents.push(project.content);
        replacements.push(project.replacements);
        components.push(project.components);
        locking.push(project.locking);
    });
    Strategies {
        configurations,
        replacements,
        locking,
        components,
        jvm_ecosystem: jvm.iter().copied().collect(),
        schemas,
        transforms,
        contents,
    }
}
