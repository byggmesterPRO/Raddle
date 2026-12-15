use std::{
    fmt::{self, Display, Formatter, Write},
    path,
};

use itertools::Itertools;
use serde::Deserialize;
use thiserror::Error;

use super::config::{
    DESCRIPTOR_FILE, DESCRIPTOR_VERSION, DTD_DOCTYPE, DTD_VERSION, EJB_MODULE, J2EE_NAMESPACE, J2EE_VERSION,
    JAKARTA_NAMESPACE, JAVAEE_NAMESPACE, JAVAEE_VERSIONS, JCP_NAMESPACE, JCP_VERSIONS, WEB_ARCHIVE, WEB_MODULE,
    XML_DECLARATION, XML_INDENT, XSI_NAMESPACE,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Descriptor {
    file_name: Option<FileName>,
    version: Option<String>,
    application_name: Option<String>,
    #[serde(default)]
    initialize_in_order: bool,
    description: Option<String>,
    display_name: Option<String>,
    library_directory: Option<String>,
    #[serde(default)]
    modules: Vec<Module>,
    #[serde(default)]
    security_roles: Vec<SecurityRole>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
struct FileName(String);

#[derive(Debug, Error)]
#[error("Deployment descriptor file name must be a simple name but was {0}")]
struct NotSimple(String);

impl TryFrom<String> for FileName {
    type Error = NotSimple;

    fn try_from(name: String) -> Result<Self, NotSimple> {
        if name.contains(path::is_separator) {
            Err(NotSimple(name))
        } else {
            Ok(Self(name))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Module {
    Web {
        path: String,
        #[serde(rename = "context-root")]
        context_root: String,
    },
    Typed {
        path: String,
        #[serde(rename = "type")]
        kind: String,
    },
}

impl Module {
    fn entry(&self) -> Entry<'_> {
        match self {
            Self::Web { path, context_root } => Entry::Web(path, context_root),
            Self::Typed { path, kind } => Entry::Typed(kind, path),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct SecurityRole {
    role_name: String,
    description: Option<String>,
}

#[derive(Clone, Copy)]
enum Entry<'m> {
    Web(&'m str, &'m str),
    Typed(&'m str, &'m str),
}

impl<'m> Entry<'m> {
    fn recorded(path: &'m str) -> Self {
        match path.split_at_checked(path.len().saturating_sub(WEB_ARCHIVE.len())) {
            Some((context_root, suffix)) if suffix.eq_ignore_ascii_case(WEB_ARCHIVE) => Self::Web(path, context_root),
            _ => Self::Typed(EJB_MODULE, path),
        }
    }

    const fn path(self) -> &'m str {
        match self {
            Self::Web(path, _) | Self::Typed(_, path) => path,
        }
    }

    fn write(self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Web(path, context_root) => nested(f, 2, WEB_MODULE, |f| {
                element(f, 3, "web-uri", path)?;
                element(f, 3, "context-root", context_root)
            }),
            Self::Typed(kind, path) => element(f, 2, kind, path),
        }
    }
}

impl Descriptor {
    #[must_use]
    pub fn conventional(
        self,
        (display_name, description): (Option<&str>, Option<&str>),
        library_directory: &str,
    ) -> Self {
        let owned = |value: Option<&str>| value.map(str::to_owned);
        Self {
            display_name: self.display_name.or_else(|| owned(display_name)),
            description: self.description.or_else(|| owned(description)),
            library_directory: self.library_directory.or_else(|| owned(Some(library_directory))),
            ..self
        }
    }

    pub(crate) fn file_name(&self) -> &str {
        self.file_name
            .as_ref()
            .map_or(DESCRIPTOR_FILE, |FileName(name)| name.as_str())
    }

    pub(crate) fn rendered<'d>(&'d self, recorded: &'d [String]) -> impl Display + 'd {
        fmt::from_fn(move |f| self.render(f, recorded))
    }

    fn render(&self, f: &mut Formatter<'_>, recorded: &[String]) -> fmt::Result {
        writeln!(f, "{XML_DECLARATION}")?;
        root(f, self.version.as_deref().unwrap_or(DESCRIPTOR_VERSION))?;
        [
            ("application-name", self.application_name.as_deref()),
            ("description", self.description.as_deref()),
            ("display-name", self.display_name.as_deref()),
            ("initialize-in-order", self.initialize_in_order.then_some("true")),
        ]
        .into_iter()
        .filter_map(|(name, text)| text.map(|text| (name, text)))
        .try_for_each(|(name, text)| element(f, 1, name, text))?;
        let declared = self.modules.iter().map(Module::entry);
        let recorded = recorded
            .iter()
            .map(String::as_str)
            .map(Entry::recorded)
            .filter(|entry| declared.clone().all(|module| module.path() != entry.path()));
        first(declared.clone(), |entry, other| entry.path() == other.path())
            .chain(recorded)
            .try_for_each(|entry| nested(f, 1, "module", |f| entry.write(f)))?;
        first(self.security_roles.iter(), |role, other| role == other).try_for_each(|role| {
            nested(f, 1, "security-role", |f| {
                role.description
                    .as_deref()
                    .map_or(Ok(()), |description| element(f, 2, "description", description))?;
                element(f, 2, "role-name", &role.role_name)
            })
        })?;
        self.library_directory
            .as_deref()
            .map_or(Ok(()), |directory| element(f, 1, "library-directory", directory))?;
        writeln!(f, "</application>")
    }
}

fn root(f: &mut Formatter<'_>, version: &str) -> fmt::Result {
    let escaped = Escaped(version, true);
    let namespace = match version {
        DTD_VERSION => return writeln!(f, "{DTD_DOCTYPE}\n<application version=\"{escaped}\">"),
        J2EE_VERSION => J2EE_NAMESPACE,
        _ if JAVAEE_VERSIONS.contains(&version) => JAVAEE_NAMESPACE,
        _ if JCP_VERSIONS.contains(&version) => JCP_NAMESPACE,
        _ if matches!(version.as_bytes(), [b'9'] | [b'1'..=b'9', b'0'..=b'9']) => JAKARTA_NAMESPACE,
        _ => {
            return writeln!(
                f,
                "<application xmlns=\"\" xmlns:xsi=\"{XSI_NAMESPACE}\" version=\"{escaped}\">"
            );
        }
    };
    let schema = version.split('.').format("_");
    writeln!(
        f,
        "<application xmlns=\"{namespace}\" xsi:schemaLocation=\"{namespace} {namespace}/application_{schema}.xsd\" xmlns:xsi=\"{XSI_NAMESPACE}\" version=\"{escaped}\">"
    )
}

fn first<T: Copy>(items: impl Iterator<Item = T> + Clone, same: impl Fn(&T, &T) -> bool) -> impl Iterator<Item = T> {
    items
        .clone()
        .enumerate()
        .filter(move |(index, item)| items.clone().take(*index).all(|earlier| !same(&earlier, item)))
        .map(|(_, item)| item)
}

fn element(f: &mut Formatter<'_>, depth: usize, name: &str, text: &str) -> fmt::Result {
    indent(f, depth)?;
    writeln!(f, "<{name}>{}</{name}>", Escaped(text, false))
}

fn nested(
    f: &mut Formatter<'_>,
    depth: usize,
    name: &str,
    children: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
    indent(f, depth)?;
    writeln!(f, "<{name}>")?;
    children(f)?;
    indent(f, depth)?;
    writeln!(f, "</{name}>")
}

fn indent(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    (0..depth).try_for_each(|_| f.write_str(XML_INDENT))
}

struct Escaped<'t>(&'t str, bool);

impl Display for Escaped<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self(text, attribute) = *self;
        text.chars().try_for_each(|character| match (character, attribute) {
            ('<', _) => f.write_str("&lt;"),
            ('>', _) => f.write_str("&gt;"),
            ('&', _) => f.write_str("&amp;"),
            ('"', true) => f.write_str("&quot;"),
            ('\n', true) => f.write_str("&#10;"),
            ('\r', true) => f.write_str("&#13;"),
            ('\t', true) => f.write_str("&#09;"),
            (character, _) => f.write_char(character),
        })
    }
}
