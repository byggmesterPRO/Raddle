use std::fmt;

use serde::Deserialize;
use strum::IntoStaticStr;
use thiserror::Error;

use super::{
    Capabilities, JavaTool, Toolchain,
    config::{LEGACY_LANGUAGE_VERSION, UNSPECIFIED},
    installation::Capability,
    vendor::{KnownVendor, contains_ignoring_case},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "i64")]
struct LanguageVersion(u32);

#[derive(Debug, Error)]
#[error("JavaLanguageVersion must be a positive integer, not '{0}'")]
struct NotPositive(i64);

impl TryFrom<i64> for LanguageVersion {
    type Error = NotPositive;

    fn try_from(version: i64) -> Result<Self, NotPositive> {
        u32::try_from(version)
            .ok()
            .filter(|&version| version > 0)
            .map(Self)
            .ok_or(NotPositive(version))
    }
}

impl fmt::Display for LanguageVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 <= LEGACY_LANGUAGE_VERSION {
            write!(f, "1.{}", self.0)
        } else {
            write!(f, "{}", self.0)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Vendor {
    #[default]
    #[serde(skip)]
    Any,
    Known(KnownVendor),
    Matching {
        matching: String,
    },
}

impl Vendor {
    fn test(&self, raw: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Known(known) => KnownVendor::parse(raw) == *known,
            Self::Matching { matching } => contains_ignoring_case(raw, matching),
        }
    }
}

impl fmt::Display for Vendor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => f.write_str("any vendor"),
            Self::Known(known) => f.write_str(known.display_name()),
            Self::Matching { matching } => write!(f, "vendor matching('{matching}')"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, IntoStaticStr)]
#[serde(rename_all = "kebab-case")]
enum Implementation {
    #[default]
    #[strum(serialize = "vendor-specific")]
    VendorSpecific,
    #[strum(serialize = "J9")]
    J9,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Spec {
    language_version: Option<LanguageVersion>,
    #[serde(default)]
    vendor: Vendor,
    #[serde(default)]
    implementation: Implementation,
    #[serde(default)]
    native_image_capable: bool,
}

impl Spec {
    pub(crate) const fn is_configured(&self) -> bool {
        self.language_version.is_some()
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.is_configured() || (self.vendor == Vendor::Any && self.implementation == Implementation::VendorSpecific)
    }

    pub(crate) fn required(&self, tool: JavaTool) -> Capabilities {
        let native = self.native_image_capable.then_some(Capability::NativeImage);
        Capabilities::of(tool.capability().into_iter().chain(native))
    }

    pub(crate) fn matches(&self, toolchain: &Toolchain, required: Capabilities) -> bool {
        self.language_version
            .is_some_and(|LanguageVersion(major)| toolchain.major() == Some(major))
            && self.vendor.test(toolchain.vendor())
            && toolchain.provides(required)
            && (self.implementation == Implementation::VendorSpecific
                || toolchain.provides(Capabilities::of([Capability::J9VirtualMachine])))
    }
}

impl fmt::Display for Spec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("{languageVersion=")?;
        match self.language_version {
            Some(version) => write!(f, "{version}")?,
            None => f.write_str(UNSPECIFIED)?,
        }
        write!(
            f,
            ", vendor={}, implementation={}, nativeImageCapable={}}}",
            self.vendor,
            <&str>::from(self.implementation),
            self.native_image_capable
        )
    }
}
