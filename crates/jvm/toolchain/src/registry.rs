use std::path::Path;

use thiserror::Error;

use super::{
    config::AUTO_DOWNLOAD_PROPERTY,
    discovery,
    environment::Environment,
    installation::{Capabilities, JavaTool, Toolchain},
    spec::Spec,
    system::{self, Os},
};

#[derive(Debug, Error)]
#[error("{0}")]
pub struct Unavailable(String);

#[derive(Debug, Error)]
enum Reason<'a> {
    #[error("Could not find a Java installation: set JAVA_HOME or put javac on the PATH.")]
    NoCurrent,
    #[error(
        "Using toolchain specifications without setting a language version is not supported. Consider configuring the language version. Consult the upgrading guide for further information: https://docs.gradle.org/current/userguide/upgrading_version_7.html#invalid_toolchain_specification_deprecation"
    )]
    Invalid,
    #[error("Toolchain installation '{}' does not provide the required capabilities: {required}", .home.display())]
    Capabilities { home: &'a Path, required: Capabilities },
    #[error(
        "Cannot find a Java installation on your machine ({os}) matching: {spec}. {}",
        if *.download {
            "Toolchain download repositories have not been configured."
        } else {
            "Toolchain auto-provisioning is not enabled."
        }
    )]
    Unmatched { spec: &'a Spec, os: Os, download: bool },
}

impl From<Reason<'_>> for Unavailable {
    fn from(reason: Reason<'_>) -> Self {
        Self(reason.to_string())
    }
}

#[derive(Debug, Default)]
pub struct Registry {
    current: Option<Toolchain>,
    installed: Vec<Toolchain>,
    download: bool,
}

impl Registry {
    #[must_use]
    pub fn discover<'s>(environment: &impl Environment, mut specs: impl Iterator<Item = &'s Spec>) -> Self {
        let Some(first) = specs.next() else {
            return Self::default();
        };
        let current = discovery::current(environment);
        let configured = first.is_configured() || specs.any(Spec::is_configured);
        Self {
            installed: if configured {
                discovery::installations(environment, current.as_deref())
            } else {
                Vec::new()
            },
            current: current.map(Toolchain::probe),
            download: discovery::enabled(environment, AUTO_DOWNLOAD_PROPERTY),
        }
    }

    pub fn find(&self, spec: &Spec, tool: JavaTool) -> Result<&Toolchain, Unavailable> {
        if !spec.is_valid() {
            return Err(Reason::Invalid.into());
        }
        if !spec.is_configured() {
            let current = self.current.as_ref().ok_or(Reason::NoCurrent)?;
            let required = Capabilities::of(tool.capability());
            return if current.provides(required) {
                Ok(current)
            } else {
                Err(Reason::Capabilities {
                    home: current.home(),
                    required,
                }
                .into())
            };
        }
        let (required, current) = (spec.required(tool), self.current.as_ref().map(Toolchain::home));
        self.current
            .iter()
            .chain(&self.installed)
            .filter(|toolchain| spec.matches(toolchain, required))
            .map(|toolchain| (toolchain.rank(current), toolchain))
            .max_by(|(left, _), (right, _)| left.cmp(right))
            .map(|(_, toolchain)| toolchain)
            .ok_or_else(|| {
                Reason::Unmatched {
                    spec,
                    os: system::os(),
                    download: self.download,
                }
                .into()
            })
    }
}
