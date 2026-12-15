use std::{
    fmt::{self, Display, Formatter, Write},
    hash::{Hash, Hasher},
    path,
};

use itertools::Itertools;
use serde::Deserialize;
use thiserror::Error;

use super::config::{
    APPLICATION_ELEMENT, APPLICATION_NAME_ELEMENT, CONTEXT_ROOT_ELEMENT, DESCRIPTION_ELEMENT, DESCRIPTOR_FILE,
    DESCRIPTOR_VERSION, DISPLAY_NAME_ELEMENT, DTD_DOCTYPE, DTD_VERSION, EJB_MODULE, INITIALIZE_IN_ORDER_ELEMENT,
    J2EE_NAMESPACE, J2EE_VERSION, JAKARTA_NAMESPACE, JAVAEE_NAMESPACE, JAVAEE_VERSIONS, JCP_NAMESPACE, JCP_VERSIONS,
    LIBRARY_DIRECTORY_ELEMENT, MODULE_ELEMENT, ROLE_NAME_ELEMENT, SECURITY_ROLE_ELEMENT, WEB_ARCHIVE, WEB_MODULE,
    WEB_URI_ELEMENT, XML_ATTRIBUTE_ENTITIES, XML_DECLARATION, XML_ENTITIES, XML_INDENT, XML_TRUE, XSI_NAMESPACE,
};

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
    fn path(&self) -> &str {
        self.entry().path()
    }

    fn entry(&self) -> Entry<'_> {
        match self {
            Self::Web { path, context_root } => Entry::Web(path, context_root),
            Self::Typed { path, kind } => Entry::Typed(kind, path),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
    const fn recorded(path: &'m str) -> Self {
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
                element(f, 3, WEB_URI_ELEMENT, path)?;
                element(f, 3, CONTEXT_ROOT_ELEMENT, context_root)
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
            (APPLICATION_NAME_ELEMENT, self.application_name.as_deref()),
            (DESCRIPTION_ELEMENT, self.description.as_deref()),
            (DISPLAY_NAME_ELEMENT, self.display_name.as_deref()),
            (
                INITIALIZE_IN_ORDER_ELEMENT,
                self.initialize_in_order.then_some(XML_TRUE),
            ),
        ]
        .into_iter()
        .filter_map(|(name, text)| text.map(|text| (name, text)))
        .try_for_each(|(name, text)| element(f, 1, name, text))?;
        let modules = &self.modules;
        let declared = modules
            .iter()
            .enumerate()
            .filter(|&(index, module)| modules[..index].iter().all(|earlier| earlier.path() != module.path()))
            .map(|(_, module)| module.entry());
        let recorded = recorded
            .iter()
            .map(String::as_str)
            .filter(|&path| modules.iter().all(|module| module.path() != path))
            .map(Entry::recorded);
        declared
            .chain(recorded)
            .try_for_each(|entry| nested(f, 1, MODULE_ELEMENT, |f| entry.write(f)))?;
        let roles = &self.security_roles;
        roles
            .iter()
            .enumerate()
            .filter(|&(index, role)| !roles[..index].contains(role))
            .try_for_each(|(_, role)| {
                nested(f, 1, SECURITY_ROLE_ELEMENT, |f| {
                    role.description
                        .as_deref()
                        .map_or(Ok(()), |description| element(f, 2, DESCRIPTION_ELEMENT, description))?;
                    element(f, 2, ROLE_NAME_ELEMENT, &role.role_name)
                })
            })?;
        self.library_directory
            .as_deref()
            .map_or(Ok(()), |directory| element(f, 1, LIBRARY_DIRECTORY_ELEMENT, directory))?;
        writeln!(f, "</{APPLICATION_ELEMENT}>")
    }
}

impl Hash for Descriptor {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let name = self.file_name();
        state.write(&u64::try_from(name.len()).unwrap_or(u64::MAX).to_le_bytes());
        state.write(name.as_bytes());
        write!(Feed(state), "{}", self.rendered(&[])).unwrap_or_default();
    }
}

struct Feed<'h, H>(&'h mut H);

impl<H: Hasher> Write for Feed<'_, H> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

fn root(f: &mut Formatter<'_>, version: &str) -> fmt::Result {
    let escaped = Attribute(version);
    let namespace = match version {
        DTD_VERSION => return writeln!(f, "{DTD_DOCTYPE}\n<{APPLICATION_ELEMENT} version=\"{escaped}\">"),
        J2EE_VERSION => J2EE_NAMESPACE,
        _ if JAVAEE_VERSIONS.contains(&version) => JAVAEE_NAMESPACE,
        _ if JCP_VERSIONS.contains(&version) => JCP_NAMESPACE,
        _ if matches!(version.as_bytes(), [b'9'] | [b'1'..=b'9', b'0'..=b'9']) => JAKARTA_NAMESPACE,
        _ => {
            return writeln!(
                f,
                "<{APPLICATION_ELEMENT} xmlns=\"\" xmlns:xsi=\"{XSI_NAMESPACE}\" version=\"{escaped}\">"
            );
        }
    };
    let schema = version.split('.').format("_");
    writeln!(
        f,
        "<{APPLICATION_ELEMENT} xmlns=\"{namespace}\" xsi:schemaLocation=\"{namespace} {namespace}/application_{schema}.xsd\" xmlns:xsi=\"{XSI_NAMESPACE}\" version=\"{escaped}\">"
    )
}

fn element(f: &mut Formatter<'_>, depth: usize, name: &str, text: &str) -> fmt::Result {
    indent(f, depth)?;
    writeln!(f, "<{name}>{}</{name}>", Text(text))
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

struct Text<'t>(&'t str);

struct Attribute<'t>(&'t str);

impl Display for Text<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        escape(f, self.0, &[])
    }
}

impl Display for Attribute<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        escape(f, self.0, &XML_ATTRIBUTE_ENTITIES)
    }
}

fn escape(f: &mut Formatter<'_>, text: &str, entities: &[(char, &str)]) -> fmt::Result {
    text.chars().try_for_each(|character| {
        match XML_ENTITIES
            .iter()
            .chain(entities)
            .find(|&&(escaped, _)| escaped == character)
        {
            Some(&(_, entity)) => f.write_str(entity),
            None => f.write_char(character),
        }
    })
}
