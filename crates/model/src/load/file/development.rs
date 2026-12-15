use std::{collections::BTreeMap, mem};

use serde::Deserialize;

use super::{
    Action, Development, DevelopmentError, FilePattern, Implementation, LoadError, MissingValue, Name, Notations,
    PluginDescriptor, PublishingFile, Resolve, Task, TaskFile, TaskProperty, TaskType, Unresolved,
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
        let (mut developed, untouched) = if maven && automated_publishing.unwrap_or(true) {
            (Some(publishing.unwrap_or_default().developed()?), None)
        } else {
            (None, publishing)
        };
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
                    return Err(LoadError::from(DevelopmentError::MissingImplementationClass(name)));
                };
                if let Some(developed) = developed.as_mut() {
                    developed.mark(
                        (name.as_str(), id.as_deref().unwrap_or(&name)),
                        (display_name, description),
                    )?;
                }
                Ok(PluginDescriptor::new(id.unwrap_or(name), implementation_class))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(task) = tasks.get_mut(PLUGIN_DESCRIPTORS_TASK) {
            let declared = TaskFile {
                declarations: Some(descriptors),
                ..TaskFile::default()
            };
            *task = mem::take(task).configure(declared);
        }
        Ok(developed.or(untouched))
    }
}

pub struct Developing {
    plugin_classpath: Notations,
    declarations: Option<Vec<PluginDescriptor>>,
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
