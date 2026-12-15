use std::{fmt, path::Path};

use serde::{Deserialize, Serialize};
use ureq::Agent;
use url::{ParseError, Url};

use super::{
    config::{
        DISTRIBUTION_NAME, FILE_SCHEME, HEAD_OK, HEAD_TIMEOUT, HIDDEN_USER, HTTP_SCHEME, RELEASES, SERVICES, SNAPSHOTS,
        ZIP_SUFFIX,
    },
    error::{Conversion, WrapperError},
    version,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DistributionType {
    #[default]
    Bin,
    All,
}

impl DistributionType {
    const ALL: [Self; 2] = [Self::Bin, Self::All];

    pub fn parse(text: &str) -> Result<Self, Conversion> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.classifier().eq_ignore_ascii_case(text))
            .ok_or_else(|| Conversion::DistributionType(text.to_owned()))
    }

    pub fn of(url: &str) -> Option<Self> {
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or_default();
        Self::ALL.into_iter().find(|kind| {
            name.strip_suffix(ZIP_SUFFIX)
                .and_then(|name| name.strip_suffix(kind.classifier()))
                .is_some_and(|name| name.ends_with('-'))
        })
    }

    const fn classifier(self) -> &'static str {
        match self {
            Self::Bin => "bin",
            Self::All => "all",
        }
    }
}

pub fn url(gradle: &str, kind: DistributionType) -> String {
    let repository = if version::is_snapshot(gradle) {
        SNAPSHOTS
    } else {
        RELEASES
    };
    format!(
        "{SERVICES}{repository}/{DISTRIBUTION_NAME}-{gradle}-{}{ZIP_SUFFIX}",
        kind.classifier()
    )
}

pub fn validate(url: &str, root: &Path, offline: bool) -> Result<(), WrapperError> {
    match Url::parse(url) {
        Ok(uri) if uri.scheme() == FILE_SCHEME => exists(&uri),
        Ok(uri) if uri.scheme().starts_with(HTTP_SCHEME) && !offline => head(&uri),
        Ok(_) => Ok(()),
        Err(ParseError::RelativeUrlWithoutBase) => Url::from_file_path(root.join(url))
            .map_err(|()| WrapperError::Unparsable)
            .and_then(|uri| exists(&uri)),
        Err(_) => Err(WrapperError::Unparsable),
    }
}

fn exists(uri: &Url) -> Result<(), WrapperError> {
    uri.to_file_path()
        .is_ok_and(|path| path.exists())
        .then_some(())
        .ok_or_else(|| unreachable(uri))
}

fn head(uri: &Url) -> Result<(), WrapperError> {
    let agent: Agent = Agent::config_builder()
        .timeout_connect(Some(HEAD_TIMEOUT))
        .timeout_recv_response(Some(HEAD_TIMEOUT))
        .build()
        .into();
    agent
        .head(uri.as_str())
        .call()
        .is_ok_and(|response| response.status().as_u16() == HEAD_OK)
        .then_some(())
        .ok_or_else(|| unreachable(uri))
}

fn unreachable(uri: &Url) -> WrapperError {
    WrapperError::Unreachable(safe(uri).to_string())
}

fn safe(uri: &Url) -> impl fmt::Display + '_ {
    fmt::from_fn(move |f| {
        write!(f, "{}:", uri.scheme())?;
        if let Some(host) = uri.host_str().filter(|host| !host.is_empty()) {
            let hidden = if uri.username().is_empty() && uri.password().is_none() {
                ""
            } else {
                HIDDEN_USER
            };
            write!(f, "//{hidden}{host}")?;
            uri.port().map_or(Ok(()), |port| write!(f, ":{port}"))?;
        }
        f.write_str(uri.path())?;
        uri.query().map_or(Ok(()), |query| write!(f, "?{query}"))?;
        uri.fragment().map_or(Ok(()), |fragment| write!(f, "#{fragment}"))
    })
}
