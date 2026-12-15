use serde::Deserialize;

use super::{Compile, FilePattern, Notations, Patterns, Resolve, Unresolved, extended, files, patterns};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct OptionsFile {
    annotation_processor_path: Notations,
    header_output_directory: Option<String>,
    generated_source_output_directory: Option<String>,
    compiler_args: Option<Vec<String>>,
    java_module_version: Option<String>,
    release: Option<u8>,
}

impl OptionsFile {
    pub(super) fn configure(self, configuration: Self) -> Self {
        Self {
            annotation_processor_path: configuration
                .annotation_processor_path
                .or(self.annotation_processor_path),
            header_output_directory: configuration.header_output_directory.or(self.header_output_directory),
            generated_source_output_directory: configuration
                .generated_source_output_directory
                .or(self.generated_source_output_directory),
            compiler_args: extended(self.compiler_args, configuration.compiler_args),
            java_module_version: configuration.java_module_version.or(self.java_module_version),
            release: configuration.release.or(self.release),
        }
    }

    pub(super) fn compile(
        self,
        (source, classpath, destination): (Patterns, Notations, String),
        resolver: &impl Resolve,
    ) -> Result<Compile, Unresolved> {
        let Self {
            annotation_processor_path,
            header_output_directory,
            generated_source_output_directory,
            compiler_args,
            java_module_version,
            release,
        } = self;
        Ok(Compile {
            source: patterns(source, resolver)?,
            inputs: {
                let mut inputs = files(classpath, resolver)?;
                let split = inputs.len();
                inputs.extend(files(annotation_processor_path, resolver)?);
                (inputs, split)
            },
            destination: FilePattern::path(destination),
            headers: header_output_directory,
            generated: generated_source_output_directory,
            arguments: compiler_args.unwrap_or_default(),
            module_version: java_module_version,
            infer_module_path: resolver.infers_module_path(),
            release,
            compatibility: resolver.compatibility(),
        })
    }
}
