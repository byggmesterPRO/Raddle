use std::collections::BTreeMap;

use serde::Deserialize;

use super::{
    Action, Descriptor, Development, FilePattern, Implementation, LoadError, LoadErrorKind, MissingValue, Name,
    Notations, PublishingFile, Resolve, Task, TaskFile, TaskProperty, TaskType, Unresolved,
    config::PLUGIN_DESCRIPTORS_TASK, files,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct GradlePluginFile {
    #[serde(default)]
    plugins: BTreeMap<String, DeclarationFile>,
    automated_publishing: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct DeclarationFile {
    id: Option<String>,
    implementation_class: Option<String>,
    display_name: Option<String>,
    description: Option<String>,
}

impl GradlePluginFile {
    pub(crate) fn configure(
        self,
        tasks: &mut BTreeMap<Name<Task>, TaskFile>,
        (publishing, maven): (Option<PublishingFile>, bool),
    ) -> Result<Option<PublishingFile>, LoadError> {
        let Self {
            plugins,
            automated_publishing,
        } = self;
        let automated = maven && automated_publishing.unwrap_or(true);
        let mut publishing = if automated {
            Some(publishing.unwrap_or_default().developed())
        } else {
            publishing
        };
        let mut marking = publishing.as_mut().filter(|_| automated);
        let descriptors = plugins
            .into_iter()
            .map(|(name, declaration)| {
                let DeclarationFile {
                    id,
                    implementation_class,
                    display_name,
                    description,
                } = declaration;
                let Some(implementation_class) = implementation_class else {
                    return Err(LoadError::from(LoadErrorKind::MissingImplementationClass(name)));
                };
                if let Some(marking) = marking.as_deref_mut() {
                    marking.mark(&name, id.as_deref().unwrap_or(&name), (display_name, description));
                }
                Ok(Descriptor {
                    id: id.unwrap_or(name),
                    implementation_class,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(task) = tasks.get_mut(PLUGIN_DESCRIPTORS_TASK) {
            task.declarations = Some(descriptors);
        }
        Ok(publishing)
    }
}

pub struct Developing {
    plugin_classpath: Notations,
    declarations: Option<Vec<Descriptor>>,
}

impl TaskFile {
    pub(super) const fn developing(&mut self) -> Developing {
        Developing {
            plugin_classpath: self.plugin_classpath.take(),
            declarations: self.declarations.take(),
        }
    }
}

impl Developing {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        self.plugin_classpath
            .is_some()
            .then_some(TaskProperty::PluginClasspath)
            .into_iter()
    }

    pub fn implementation(
        self,
        task_type: TaskType,
        output: Option<String>,
        resolver: &impl Resolve,
    ) -> Result<Implementation, Unresolved> {
        let Some(output) = output.map(FilePattern::path) else {
            return Ok(Implementation::Invalid(MissingValue::new(
                task_type,
                TaskProperty::OutputDirectory,
            )));
        };
        Ok(Implementation::Action(Action::PluginDevelopment(
            if task_type == TaskType::PluginUnderTestMetadata {
                Development::Metadata(files(self.plugin_classpath, resolver)?, output)
            } else {
                Development::Descriptors(self.declarations.unwrap_or_default(), output)
            },
        )))
    }
}
