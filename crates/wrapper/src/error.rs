use std::{io, path::PathBuf};

use miette::Diagnostic;
use raddle_option::TaskOption;
use thiserror::Error;

#[derive(Debug)]
pub enum Misconfigured {
    Option(TaskOption, Conversion),
    Version(VersionError),
}

#[derive(Debug, Error)]
pub enum Conversion {
    #[error("Cannot convert value '{0}' to type Integer")]
    Integer(String),
    #[error(
        "Cannot convert string value '{0}' to an enum value of type 'raddle.Wrapper$DistributionType' (valid case insensitive values: BIN, ALL)"
    )]
    DistributionType(String),
}

#[derive(Debug, Error, Diagnostic)]
#[error("Invalid version specified for argument '--gradle-version'")]
#[diagnostic(code(raddle::wrapper_version))]
pub struct VersionError(#[source] pub(crate) InvalidVersion);

#[derive(Debug, Error)]
#[error("'{0}' is not a valid Gradle version string (examples: '9.0.0', '9.1.0-rc-1')")]
pub struct InvalidVersion(pub(crate) String);

#[derive(Debug, Error)]
pub enum WrapperError {
    #[error("Unable to resolve Gradle version for '{0}'.")]
    Unresolved(String),
    #[error("Unable to resolve list of Gradle versions for '{0}'.")]
    Unlisted(u32),
    #[error("There is currently no version information available for '{0}'.")]
    Unavailable(String),
    #[error("Invalid version specified for argument '--gradle-version': no final version found for major version {0}")]
    NoFinalMajor(u32),
    #[error("Invalid version specified for argument '--gradle-version': no final version found for version {0}.{1}")]
    NoFinal(u32, u32),
    #[error(
        "gradle-wrapper.properties contains distributionSha256Sum property, but the wrapper configuration does not have one. Specify one in the wrapper task configuration or with the --gradle-distribution-sha256-sum task option. You can find checksums for all Gradle releases at https://gradle.org/release-checksums"
    )]
    Checksum,
    #[error("Distribution URL String cannot be parsed. Please check the value set with --gradle-distribution-url.")]
    Unparsable,
    #[error(
        "Test of distribution url {0} failed. Please check the values set with --gradle-distribution-url and --gradle-version."
    )]
    Unreachable(String),
    #[error("Invalid value '{value}' for property '{property}' in '{}'.", .file.display())]
    Property {
        value: String,
        property: &'static str,
        file: PathBuf,
    },
    #[error("Cannot locate wrapper JAR resource.")]
    Jar,
    #[error("Could not write to file '{}'.", .path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Could not read file '{}'.", .path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: java_properties::PropertiesError,
    },
}
