use std::{fmt, path::Path};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use url::{ParseError, Url};

use super::{
    config::{
        ALL, AUTHORITY_ENDS, AUTHORITY_START, AUTHORIZATION, BASIC, BIN, CLASSIFIER_SEPARATOR, DISTRIBUTION_NAME,
        FILE_SCHEME, HEAD_OK, HIDDEN_USER, HTTP_SCHEME, PATH_SEPARATOR, RELEASES, SERVICES, SNAPSHOTS, URL_SUFFIXES,
        USER_INFO_END, ZIP_SUFFIX,
    },
    error::{Conversion, WrapperError},
    network, version,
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
        let path = url.split(URL_SUFFIXES).next().unwrap_or_default();
        let name = path.rsplit(PATH_SEPARATOR).next().unwrap_or_default();
        Self::ALL.into_iter().find(|kind| {
            name.strip_suffix(ZIP_SUFFIX)
                .and_then(|name| name.strip_suffix(kind.classifier()))
                .is_some_and(|name| name.ends_with(CLASSIFIER_SEPARATOR))
        })
    }

    const fn classifier(self) -> &'static str {
        match self {
            Self::Bin => BIN,
            Self::All => ALL,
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
        "{SERVICES}{repository}{PATH_SEPARATOR}{DISTRIBUTION_NAME}{CLASSIFIER_SEPARATOR}{gradle}{CLASSIFIER_SEPARATOR}{}{ZIP_SUFFIX}",
        kind.classifier()
    )
}

pub fn validate(url: &str, root: &Path, offline: bool) -> Result<(), WrapperError> {
    match Url::parse(url) {
        Ok(uri) if uri.scheme() == FILE_SCHEME => found(uri.to_file_path().is_ok_and(|path| path.exists()), url),
        Ok(uri) if uri.scheme().starts_with(HTTP_SCHEME) && !offline => head(url),
        Ok(_) => Ok(()),
        Err(ParseError::RelativeUrlWithoutBase) => {
            let path = root.join(url);
            found(
                path.exists(),
                Url::from_file_path(&path).as_ref().map_or(url, Url::as_str),
            )
        }
        Err(_) => Err(WrapperError::Unparsable),
    }
}

fn head(url: &str) -> Result<(), WrapperError> {
    let credentials = parts(url).and_then(|(scheme, authority, tail)| {
        authority
            .rsplit_once(USER_INFO_END)
            .map(|(user, host)| (scheme, user, host, tail))
    });
    let request = match credentials {
        Some((scheme, user, host, tail)) => network::agent()
            .head(format!("{scheme}{AUTHORITY_START}{host}{tail}"))
            .header(AUTHORIZATION, format!("{BASIC}{}", STANDARD.encode(user))),
        None => network::agent().head(url),
    };
    found(
        request
            .call()
            .is_ok_and(|response| response.status().as_u16() == HEAD_OK),
        url,
    )
}

fn found(exists: bool, url: &str) -> Result<(), WrapperError> {
    exists
        .then_some(())
        .ok_or_else(|| WrapperError::Unreachable(safe(url).to_string()))
}

fn parts(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once(AUTHORITY_START)?;
    let (authority, tail) = rest.split_at(rest.find(AUTHORITY_ENDS).unwrap_or(rest.len()));
    Some((scheme, authority, tail))
}

fn safe(url: &str) -> impl fmt::Display + '_ {
    fmt::from_fn(move |f| match parts(url) {
        Some((scheme, "", tail)) => write!(f, "{scheme}:{tail}"),
        Some((scheme, authority, tail)) => match authority.rsplit_once(USER_INFO_END) {
            Some((_, host)) => write!(f, "{scheme}{AUTHORITY_START}{HIDDEN_USER}{host}{tail}"),
            None => write!(f, "{scheme}{AUTHORITY_START}{authority}{tail}"),
        },
        None => f.write_str(url),
    })
}
