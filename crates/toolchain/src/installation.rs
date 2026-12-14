use std::{
    cmp::Reverse,
    env::consts::EXE_EXTENSION,
    fmt, fs,
    path::{Path, PathBuf},
};

use enum_map::{Enum, EnumMap};
use strum::IntoStaticStr;

use super::{
    config::{
        BINARIES, IMPLEMENTOR_KEY, J9_VARIANT, JAR_TOOL, JAVA_VERSION_KEY, JVM_VARIANT_KEY, NATIVE_IMAGE_TOOL,
        RELEASE_FILE, RELEASE_QUOTE, RELEASE_SEPARATOR, WINDOWS_SCRIPT,
    },
    vendor::{KnownVendor, contains_ignoring_case},
    version::{Version, major_version},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub enum JavaTool {
    Java,
    Javac,
    Javadoc,
}

impl JavaTool {
    #[must_use]
    pub const fn property(self) -> &'static str {
        match self {
            Self::Java => "javaLauncher",
            Self::Javac => "javaCompiler",
            Self::Javadoc => "javadocTool",
        }
    }

    pub(crate) const fn capability(self) -> Option<Capability> {
        match self {
            Self::Java => None,
            Self::Javac => Some(Capability::JavaCompiler),
            Self::Javadoc => Some(Capability::JavadocTool),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum, IntoStaticStr)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum Capability {
    JavaCompiler,
    JavadocTool,
    JarTool,
    J9VirtualMachine,
    NativeImage,
}

#[derive(Debug, Clone, Copy)]
pub struct Capabilities(EnumMap<Capability, bool>);

impl Capabilities {
    pub(crate) fn of(capabilities: impl IntoIterator<Item = Capability>) -> Self {
        capabilities.into_iter().fold(Self(EnumMap::default()), |mut set, capability| {
            set.0[capability] = true;
            set
        })
    }
}

impl fmt::Display for Capabilities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        self.0
            .iter()
            .filter(|&(_, &present)| present)
            .enumerate()
            .try_for_each(|(index, (capability, _))| {
                let separator = if index > 0 { ", " } else { "" };
                write!(f, "{separator}{}", <&str>::from(capability))
            })?;
        f.write_str("]")
    }
}

#[derive(Debug)]
pub struct Toolchain {
    home: PathBuf,
    release: Option<String>,
    capabilities: Capabilities,
}

type Rank<'a> = (bool, bool, bool, bool, Reverse<KnownVendor>, Version<'a>, &'a Path);

impl Toolchain {
    pub(crate) fn probe(home: PathBuf) -> Self {
        let release = fs::read_to_string(home.join(RELEASE_FILE)).ok();
        let j9 =
            value(release.as_deref(), JVM_VARIANT_KEY).is_some_and(|variant| contains_ignoring_case(variant, J9_VARIANT));
        let found = |tool: &str| binary(&home, tool).exists();
        let capabilities = Capabilities(EnumMap::from_fn(|capability| match capability {
            Capability::JavaCompiler => found(JavaTool::Javac.into()),
            Capability::JavadocTool => found(JavaTool::Javadoc.into()),
            Capability::JarTool => found(JAR_TOOL),
            Capability::J9VirtualMachine => j9,
            Capability::NativeImage => {
                found(NATIVE_IMAGE_TOOL)
                    || (cfg!(windows)
                        && home
                            .join(BINARIES)
                            .join(NATIVE_IMAGE_TOOL)
                            .with_extension(WINDOWS_SCRIPT)
                            .exists())
            }
        }));
        Self {
            home,
            release,
            capabilities,
        }
    }

    #[must_use]
    pub fn tool(&self, tool: JavaTool) -> PathBuf {
        binary(&self.home, tool.into())
    }

    #[must_use]
    pub fn major(&self) -> Option<u32> {
        value(self.release.as_deref(), JAVA_VERSION_KEY).and_then(major_version)
    }

    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn vendor(&self) -> &str {
        value(self.release.as_deref(), IMPLEMENTOR_KEY).unwrap_or_default()
    }

    pub(crate) fn provides(&self, required: Capabilities) -> bool {
        required
            .0
            .iter()
            .all(|(capability, &needed)| !needed || self.capabilities.0[capability])
    }

    pub(crate) fn rank(&self, current: Option<&Path>) -> Rank<'_> {
        let capabilities = &self.capabilities.0;
        (
            current == Some(self.home.as_path()),
            capabilities[Capability::JavaCompiler],
            capabilities[Capability::JavadocTool],
            capabilities[Capability::JarTool],
            Reverse(KnownVendor::parse(self.vendor())),
            Version::parse(value(self.release.as_deref(), JAVA_VERSION_KEY).unwrap_or_default()),
            &self.home,
        )
    }
}

pub(crate) fn executable(dir: &Path, name: &str) -> PathBuf {
    dir.join(name).with_extension(EXE_EXTENSION)
}

pub(crate) fn binary(home: &Path, name: &str) -> PathBuf {
    executable(&home.join(BINARIES), name)
}

fn value<'a>(release: Option<&'a str>, key: &str) -> Option<&'a str> {
    release?
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(RELEASE_SEPARATOR))
        .map(|value| value.trim_matches(RELEASE_QUOTE))
}
