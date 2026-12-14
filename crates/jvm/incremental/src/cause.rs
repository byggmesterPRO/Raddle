use std::fmt::{self, Display, Write};

use serde::{Deserialize, Serialize};

use super::config::{BINARY_SEPARATOR, PACKAGE_SEPARATOR};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    Added,
    Modified,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause<'a> {
    Unavailable,
    Missing,
    Roots,
    ModuleInfo,
    Module(&'a str),
    SourceRetention(&'a str),
    Unanalyzable(&'a str),
    Constant(&'a str),
    Processing,
    Resource(&'a str, Change),
}

impl Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Removed => "removed",
        })
    }
}

impl Display for Cause<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Unavailable => f.write_str(
                "no incremental change information is available. This is usually caused by clean builds or changing compiler arguments",
            ),
            Self::Missing => f.write_str("no previous compilation result is available"),
            Self::Roots => f.write_str("the source roots could not be inferred"),
            Self::ModuleInfo => f.write_str("module-info has changed"),
            Self::Module(name) => write!(f, "module-info of '{name}' has changed"),
            Self::SourceRetention(name) => write!(f, "source retention annotation '{name}' has changed"),
            Self::Unanalyzable(name) => write!(
                f,
                "{name} could not be analyzed for incremental compilation. See the debug log for more details"
            ),
            Self::Constant(class) => {
                f.write_str("an inlineable constant in '")?;
                class.split(PACKAGE_SEPARATOR).enumerate().try_for_each(|(index, part)| {
                    if index > 0 {
                        f.write_char(BINARY_SEPARATOR)?;
                    }
                    f.write_str(part)
                })?;
                f.write_str("' has changed")
            }
            Self::Processing => f.write_str("the chosen compiler did not support incremental annotation processing"),
            Self::Resource(name, change) => write!(f, "resource '{name}' has been {change}"),
        }
    }
}
