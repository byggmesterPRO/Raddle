mod config;
mod distribution;
mod error;
mod network;
mod properties;
mod version;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    borrow::Cow,
    fmt, fs, io,
    path::{Path, PathBuf},
};

use raddle_option::{Argument, TaskOption};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
use config::EXECUTABLE_MODE;
use config::{
    BATCH_SCRIPT, DEFAULT_BASE, DEFAULT_NETWORK_TIMEOUT, DEFAULT_PATH, DEFAULT_RETRIES, DEFAULT_RETRY_BACK_OFF,
    DEFAULT_VALIDATE, DISTRIBUTION_BASE, DISTRIBUTION_PATH, DISTRIBUTION_SHA_256_SUM, DISTRIBUTION_URL, GRADLE_VERSION,
    JAR_FILE, NETWORK_TIMEOUT, PROPERTIES_FILE, RETRIES, RETRY_BACK_OFF, UNIX_SCRIPT, VALIDATE_DISTRIBUTION_URL,
    WRAPPER_DIR, ZIP_STORE_BASE, ZIP_STORE_PATH,
};
use distribution::DistributionType;
use properties::{Existing, entry};
use version::Request;

pub use error::{Conversion, Misconfigured, VersionError, WrapperError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrapper<'a> {
    distribution_type: Option<DistributionType>,
    #[serde(borrow)]
    sha256: Option<&'a str>,
    #[serde(borrow)]
    url: Option<&'a str>,
    #[serde(borrow)]
    version: Option<Request<'a>>,
    network_timeout: Option<i32>,
    retries: Option<i32>,
    retry_back_off_ms: Option<i32>,
    validate_url: Option<bool>,
}

impl<'a> Wrapper<'a> {
    pub const DEFAULT: Self = Self {
        distribution_type: None,
        sha256: None,
        url: None,
        version: None,
        network_timeout: None,
        retries: None,
        retry_back_off_ms: None,
        validate_url: None,
    };

    pub fn configure(arguments: &[Argument<'a>]) -> Result<Self, Misconfigured> {
        let value = |wanted: TaskOption| {
            arguments
                .iter()
                .find(|(option, _)| *option == wanted)
                .and_then(|&(_, value)| value)
        };
        let number = |option: TaskOption| {
            value(option)
                .map(|text| {
                    text.trim()
                        .parse()
                        .map_err(|_| Misconfigured::Option(option, Conversion::Integer(text.to_owned())))
                })
                .transpose()
        };
        Ok(Self {
            distribution_type: value(TaskOption::DistributionType)
                .map(|text| {
                    DistributionType::parse(text)
                        .map_err(|cause| Misconfigured::Option(TaskOption::DistributionType, cause))
                })
                .transpose()?,
            sha256: value(TaskOption::GradleDistributionSha256Sum),
            url: value(TaskOption::GradleDistributionUrl),
            version: value(TaskOption::GradleVersion)
                .map(version::request)
                .transpose()
                .map_err(Misconfigured::Version)?,
            network_timeout: number(TaskOption::NetworkTimeout)?,
            retries: number(TaskOption::Retries)?,
            retry_back_off_ms: number(TaskOption::RetryBackOffMs)?,
            validate_url: arguments.iter().rev().find_map(|&(option, _)| match option {
                TaskOption::ValidateUrl => Some(true),
                TaskOption::NoValidateUrl => Some(false),
                _ => None,
            }),
        })
    }

    pub fn generate(&self, root: &Path, offline: bool) -> Result<(), WrapperError> {
        let dir = WRAPPER_DIR.iter().fold(root.to_path_buf(), |dir, part| dir.join(part));
        let file = dir.join(PROPERTIES_FILE);
        let existing = Existing::read(&file)?;
        let gradle = version::resolve(self.version, offline)?;
        let current = gradle == GRADLE_VERSION;
        let pinned = existing.get(DISTRIBUTION_SHA_256_SUM);
        if !current && self.sha256.is_none() && pinned.is_some() {
            return Err(WrapperError::Checksum);
        }
        let kind = self
            .distribution_type
            .or_else(|| {
                self.url
                    .is_none()
                    .then(|| existing.get(DISTRIBUTION_URL).and_then(DistributionType::of))
                    .flatten()
            })
            .unwrap_or_default();
        let url = self
            .url
            .map_or_else(|| Cow::Owned(distribution::url(&gradle, kind)), Cow::Borrowed);
        let validate = || {
            self.validate_url
                .map_or_else(|| existing.boolean(VALIDATE_DISTRIBUTION_URL, DEFAULT_VALIDATE), Ok)
        };
        if (self.url.is_some() || self.version.is_some()) && validate()? {
            distribution::validate(&url, &dir, offline)?;
        }
        let number =
            |option: Option<i32>, property, default| option.map_or_else(|| existing.number(property, default), Ok);
        let zip_base = existing.base(ZIP_STORE_BASE, DEFAULT_BASE)?;
        let zip_path = existing.get(ZIP_STORE_PATH).unwrap_or(DEFAULT_PATH);
        let base = existing.base(DISTRIBUTION_BASE, DEFAULT_BASE)?;
        let path = existing.get(DISTRIBUTION_PATH).unwrap_or(DEFAULT_PATH);
        let sha256 = self.sha256.or_else(|| pinned.filter(|_| current));
        let validate = validate()?;
        let timeout = number(self.network_timeout, NETWORK_TIMEOUT, DEFAULT_NETWORK_TIMEOUT)?;
        let retries = number(self.retries, RETRIES, DEFAULT_RETRIES)?;
        let back_off = number(self.retry_back_off_ms, RETRY_BACK_OFF, DEFAULT_RETRY_BACK_OFF)?;
        let entries: [(&str, Option<&dyn fmt::Display>); 10] = [
            (DISTRIBUTION_BASE, Some(&base)),
            (DISTRIBUTION_PATH, Some(&path)),
            (
                DISTRIBUTION_SHA_256_SUM,
                sha256.as_ref().map(|sum| sum as &dyn fmt::Display),
            ),
            (DISTRIBUTION_URL, Some(&url)),
            (NETWORK_TIMEOUT, Some(&timeout)),
            (RETRIES, Some(&retries)),
            (RETRY_BACK_OFF, Some(&back_off)),
            (VALIDATE_DISTRIBUTION_URL, Some(&validate)),
            (ZIP_STORE_BASE, Some(&zip_base)),
            (ZIP_STORE_PATH, Some(&zip_path)),
        ];
        let mut text = String::new();
        entries
            .iter()
            .filter_map(|&(key, value)| value.map(|value| (key, value)))
            .try_for_each(|(key, value)| entry(&mut text, key, value))
            .map_err(io::Error::other)
            .and_then(|()| fs::create_dir_all(&dir))
            .and_then(|()| fs::write(&file, text))
            .map_err(|source| WrapperError::Write { path: file, source })?;
        if !dir.join(JAR_FILE).is_file() {
            return Err(WrapperError::Jar);
        }
        script(root.join(UNIX_SCRIPT.0), UNIX_SCRIPT.1, EXECUTABLE)?;
        script(root.join(BATCH_SCRIPT.0), BATCH_SCRIPT.1, |_| Ok(()))
    }
}

fn script(path: PathBuf, text: &str, finish: fn(&Path) -> io::Result<()>) -> Result<(), WrapperError> {
    fs::write(&path, text)
        .and_then(|()| finish(&path))
        .map_err(|source| WrapperError::Write { path, source })
}

#[cfg(unix)]
fn executable(path: &Path) -> io::Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(permissions.mode() | EXECUTABLE_MODE);
    fs::set_permissions(path, permissions)
}

#[cfg(not(unix))]
const EXECUTABLE: fn(&Path) -> io::Result<()> = |_| Ok(());

#[cfg(unix)]
const EXECUTABLE: fn(&Path) -> io::Result<()> = executable;
