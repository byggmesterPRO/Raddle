use std::{
    env,
    path::{Path, PathBuf},
};

use clap::{
    Args,
    builder::{StringValueParser, TypedValueParser},
};
use raddle_model::{Property, StartParameter};

use super::config::PROPERTY_SEPARATOR;

#[derive(Debug, Args)]
pub struct Start {
    #[arg(
        short = 'P',
        long = "project-prop",
        value_name = "NAME=VALUE",
        value_parser = StringValueParser::new().map(property),
        help = "Sets a project property for the build script (for example, -Pmyprop=myvalue)."
    )]
    project_properties: Vec<Property>,
    #[arg(
        short = 'D',
        long = "system-prop",
        value_name = "NAME=VALUE",
        value_parser = StringValueParser::new().map(property),
        help = "Sets a JVM system property (for example, -Dmyprop=myvalue)."
    )]
    system_properties: Vec<Property>,
    #[arg(
        short = 'g',
        long = "gradle-user-home",
        value_name = "DIR",
        help = "Specifies the Raddle user home directory. Default is ~/.gradle."
    )]
    user_home: Option<PathBuf>,
    #[arg(
        short = 'I',
        long = "init-script",
        value_name = "FILE",
        help = "Specifies an initialization script."
    )]
    init_scripts: Vec<PathBuf>,
    #[arg(long = "offline", help = "Execute the build without accessing network resources.")]
    offline: bool,
    #[arg(
        short = 'U',
        long = "refresh-dependencies",
        help = "Refreshes the state of dependencies."
    )]
    refresh_dependencies: bool,
    #[arg(
        long = "write-locks",
        help = "Persists dependency resolution for locked configurations. Ignores existing locking information if it exists."
    )]
    write_locks: bool,
    #[arg(
        short = 'M',
        long = "write-verification-metadata",
        value_name = "KINDS",
        value_delimiter = ',',
        help = "Generates checksums for dependencies used in the project (comma-separated list)."
    )]
    write_verification_metadata: Vec<String>,
    #[arg(
        short = 'F',
        long = "dependency-verification",
        value_name = "MODE",
        value_parser = ["strict", "lenient", "off"],
        help = "Configures the dependency verification mode. Values are 'strict', 'lenient' or 'off'."
    )]
    dependency_verification: Option<String>,
    #[arg(
        long = "update-locks",
        value_name = "MODULES",
        help = "Performs a partial update of the dependency lock. Allows passed-in module notations to change version."
    )]
    update_locks: Vec<String>,
}

impl Start {
    pub fn user_home(&self) -> Option<PathBuf> {
        raddle_model::user_home(self.user_home.as_deref(), &self.system_properties)
    }

    pub fn into_parameter(self, user_home: Option<&Path>) -> StartParameter<'_> {
        StartParameter::new(
            user_home,
            env::vars_os(),
            self.system_properties,
            self.project_properties,
        )
        .init_scripts(self.init_scripts)
        .offline(self.offline, self.refresh_dependencies)
        .locks(self.write_locks, self.update_locks)
        .verification(self.dependency_verification)
        .write_verification(self.write_verification_metadata)
    }
}

fn property(mut text: String) -> Property {
    let value = text.find(PROPERTY_SEPARATOR).map_or_else(String::new, |at| {
        let value = text.split_off(at + PROPERTY_SEPARATOR.len_utf8());
        text.pop();
        value
    });
    (text, value)
}

#[cfg(test)]
mod tests {
    use super::property;

    #[test]
    fn properties_split_at_the_first_separator() {
        assert_eq!(
            ["name=value", "name", "name=a=b", "=value"].map(|text| property(text.to_owned())),
            [
                ("name".to_owned(), "value".to_owned()),
                ("name".to_owned(), String::new()),
                ("name".to_owned(), "a=b".to_owned()),
                (String::new(), "value".to_owned()),
            ]
        );
    }
}
