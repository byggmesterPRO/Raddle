mod config;
mod discovery;
mod installation;
mod spec;
mod system;
mod vendor;
mod version;

use std::{
    env::{
        self,
        consts::{ARCH, OS},
    },
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
};

use thiserror::Error;

pub use installation::{Capabilities, JavaTool, Toolchain};
pub use spec::Spec;
pub use version::major_version;

use config::{ARCH_NAMES, AUTO_DOWNLOAD_PROPERTY, OS_NAMES};

pub trait Environment {
    fn property(&self, name: &str) -> Option<&str>;

    fn gradle_user_home(&self) -> Option<&Path>;

    fn variable(&self, name: &str) -> Option<OsString> {
        env::var_os(name)
    }

    fn user_home(&self) -> Option<PathBuf> {
        env::home_dir()
    }
}

#[derive(Debug, Error)]
pub enum Unavailable {
    #[error("Could not find a Java installation: set JAVA_HOME or put javac on the PATH.")]
    NoCurrent,
    #[error(
        "Using toolchain specifications without setting a language version is not supported. Consider configuring the language version. Consult the upgrading guide for further information: https://docs.gradle.org/current/userguide/upgrading_version_7.html#invalid_toolchain_specification_deprecation"
    )]
    Invalid,
    #[error("Toolchain installation '{}' does not provide the required capabilities: {required}", .home.display())]
    Capabilities { home: PathBuf, required: Capabilities },
    #[error(
        "Cannot find a Java installation on your machine ({}) matching: {spec}. {}",
        os(),
        if *.download {
            "Toolchain download repositories have not been configured."
        } else {
            "Toolchain auto-provisioning is not enabled."
        }
    )]
    Unmatched { spec: String, download: bool },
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
            installed: configured
                .then(|| discovery::installations(environment, current.as_deref()))
                .unwrap_or_default(),
            current: current.map(Toolchain::probe),
            download: discovery::enabled(environment, AUTO_DOWNLOAD_PROPERTY),
        }
    }

    pub fn find(&self, spec: &Spec, tool: JavaTool) -> Result<&Toolchain, Unavailable> {
        if !spec.is_valid() {
            return Err(Unavailable::Invalid);
        }
        if !spec.is_configured() {
            let current = self.current.as_ref().ok_or(Unavailable::NoCurrent)?;
            let required = Capabilities::of(tool.capability());
            return if current.provides(required) {
                Ok(current)
            } else {
                Err(Unavailable::Capabilities {
                    home: current.home().to_path_buf(),
                    required,
                })
            };
        }
        let (required, current) = (spec.required(tool), self.current.as_ref().map(Toolchain::home));
        self.current
            .iter()
            .chain(&self.installed)
            .filter(|toolchain| spec.matches(toolchain, required))
            .max_by(|left, right| left.rank(current).cmp(&right.rank(current)))
            .ok_or_else(|| Unavailable::Unmatched {
                spec: spec.to_string(),
                download: self.download,
            })
    }
}

fn os() -> impl fmt::Display {
    let named = |names: &[(&str, &'static str)], key: &'static str| {
        names.iter().find(|(name, _)| *name == key).map_or(key, |&(_, named)| named)
    };
    fmt::from_fn(move |f| write!(f, "{} {}", named(&OS_NAMES, OS), named(&ARCH_NAMES, ARCH)))
}
