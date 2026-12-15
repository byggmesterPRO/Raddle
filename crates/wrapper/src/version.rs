use std::{borrow::Cow, fmt, sync::LazyLock};

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use super::{
    config::{
        DYNAMIC_VERSIONS, GRADLE_VERSION, MAJOR_PART, SEMANTIC_MAJOR, SERVICES, SNAPSHOT_PART, SNAPSHOT_STAGES,
        STAGE_NAME_PART, STAGE_PART, VERSION_PART, VERSION_PATTERN, VERSION_SEPARATOR, VERSIONS,
    },
    error::{InvalidVersion, Resolutions, VersionError, WrapperError},
    network,
};

static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(VERSION_PATTERN).expect("the gradle version pattern compiles"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request<'a> {
    Dynamic { name: &'a str, suffix: &'a str },
    Semantic { major: u32, minor: Option<u32> },
    Exact(&'a str),
}

#[derive(Deserialize)]
struct Release<'a> {
    #[serde(borrow)]
    version: Option<&'a str>,
}

pub fn request(text: &str) -> Result<Request<'_>, VersionError> {
    if let Some(&(name, suffix)) = DYNAMIC_VERSIONS.iter().find(|(name, _)| *name == text) {
        return Ok(Request::Dynamic { name, suffix });
    }
    let (major, minor) = text
        .split_once(VERSION_SEPARATOR)
        .map_or((text, None), |(major, minor)| (major, Some(minor)));
    let semantic = number(major).zip(minor.map_or(Some(None), |minor| number(minor).map(Some)));
    match semantic {
        Some((major, minor)) if major >= SEMANTIC_MAJOR => Ok(Request::Semantic { major, minor }),
        _ => VERSION
            .is_match(text)
            .then_some(Request::Exact(text))
            .ok_or_else(|| VersionError {
                cause: InvalidVersion(text.to_owned()),
                resolutions: Resolutions,
            }),
    }
}

pub fn resolve(request: Option<Request<'_>>, offline: bool) -> Result<Cow<'_, str>, WrapperError> {
    let online = |path: &dyn fmt::Display| (!offline).then(|| fetch(path)).flatten();
    match request {
        None => Ok(Cow::Borrowed(GRADLE_VERSION)),
        Some(Request::Exact(version)) => Ok(Cow::Borrowed(version)),
        Some(Request::Dynamic { name, suffix }) => {
            let json = online(&suffix).ok_or_else(|| WrapperError::Unresolved {
                name: name.to_owned(),
                resolutions: Resolutions,
            })?;
            serde_json::from_str::<Release<'_>>(&json)
                .ok()
                .and_then(|release| release.version)
                .map(|version| Cow::Owned(version.to_owned()))
                .ok_or_else(|| WrapperError::Unavailable(name.to_owned()))
        }
        Some(Request::Semantic { major, minor }) => {
            let json = online(&major).ok_or(WrapperError::Unlisted {
                major,
                resolutions: Resolutions,
            })?;
            serde_json::from_str::<Vec<Release<'_>>>(&json)
                .unwrap_or_default()
                .iter()
                .filter_map(|release| release.version)
                .filter(|version| {
                    VERSION
                        .captures(version)
                        .is_some_and(|parts| within(&parts, major, minor))
                })
                .max_by(|left, right| parts(left).cmp(parts(right)))
                .map(|version| Cow::Owned(version.to_owned()))
                .ok_or(minor.map_or(
                    WrapperError::NoFinalMajor {
                        major,
                        resolutions: Resolutions,
                    },
                    |minor| WrapperError::NoFinal {
                        major,
                        minor,
                        resolutions: Resolutions,
                    },
                ))
        }
    }
}

pub fn is_snapshot(version: &str) -> bool {
    VERSION.captures(version).is_some_and(|parts| {
        parts.get(SNAPSHOT_PART).is_some()
            || parts
                .get(STAGE_NAME_PART)
                .is_some_and(|stage| SNAPSHOT_STAGES.contains(&stage.as_str()))
    })
}

fn number(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn within(parts: &Captures<'_>, major: u32, minor: Option<u32>) -> bool {
    let base = &parts[VERSION_PART];
    parts.get(STAGE_PART).is_none()
        && parts.get(SNAPSHOT_PART).is_none()
        && number(&parts[MAJOR_PART]) == Some(major)
        && minor.is_none_or(|minor| base.split(VERSION_SEPARATOR).nth(1).map_or(Some(0), number) == Some(minor))
}

fn parts(version: &str) -> impl Iterator<Item = u32> + '_ {
    version
        .split(VERSION_SEPARATOR)
        .map(|part| number(part).unwrap_or_default())
}

fn fetch(path: &dyn fmt::Display) -> Option<String> {
    network::agent()
        .get(format!("{SERVICES}{VERSIONS}{path}"))
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()
}
