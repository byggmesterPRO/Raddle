use std::{borrow::Cow, env, fmt, fs, io, path::Path};

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};

use super::{
    Build, ProjectId, Projects, Scope,
    config::{PROVIDER_EXPECTED, PROVIDER_SOURCES},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueSource {
    GradleProperty,
    SystemProperty,
    EnvironmentVariable,
    FileContents,
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "kebab-case")]
enum Key {
    GradleProperty,
    SystemProperty,
    EnvironmentVariable,
    FileContents,
    OrElse,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Provider {
    sources: Vec<(ValueSource, String)>,
    fallback: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MainClass {
    #[default]
    Absent,
    Application,
    Declared(Provider),
}

impl MainClass {
    fn provider<'a>(&'a self, projects: &'a Projects, project: ProjectId) -> Option<&'a Provider> {
        match self {
            Self::Absent => None,
            Self::Application => projects.main_class(project),
            Self::Declared(provider) => Some(provider),
        }
    }
}

impl Build {
    pub fn main_class<'a>(&'a self, main_class: &'a MainClass, project: ProjectId) -> io::Result<Option<Cow<'a, str>>> {
        let projects = self.projects();
        let provider = main_class.provider(projects, project);
        let (dir, gradle) = (projects.dir(project), Scope::Gradle(projects.build_root(project)));
        let property = |scope, name: &str| self.properties().get(scope, name);
        provider.map_or(Ok(None), |provider| provider.or_null(dir, gradle, &property))
    }
}

impl Provider {
    fn or_null<'a>(
        &'a self,
        dir: &Path,
        gradle: Scope,
        property: &impl Fn(Scope, &str) -> Option<&'a str>,
    ) -> io::Result<Option<Cow<'a, str>>> {
        self.sources
            .iter()
            .rev()
            .map(|(source, name)| obtain(dir, *source, property(gradle_or_system(*source, gradle), name), name))
            .find_map(Result::transpose)
            .transpose()
            .map(|value| value.or_else(|| self.fallback.as_deref().map(Cow::Borrowed)))
    }
}

const fn gradle_or_system(source: ValueSource, gradle: Scope) -> Scope {
    match source {
        ValueSource::GradleProperty => gradle,
        _ => Scope::System,
    }
}

fn obtain<'a>(
    dir: &Path,
    source: ValueSource,
    property: Option<&'a str>,
    name: &str,
) -> io::Result<Option<Cow<'a, str>>> {
    Ok(match source {
        ValueSource::GradleProperty | ValueSource::SystemProperty => property.map(Cow::Borrowed),
        ValueSource::EnvironmentVariable => env::var_os(name).map(|value| {
            Cow::Owned(
                value
                    .into_string()
                    .unwrap_or_else(|value| value.to_string_lossy().into_owned()),
            )
        }),
        ValueSource::FileContents => {
            let path = dir.join(name);
            if !path.is_file() {
                return Ok(None);
            }
            let bytes = fs::read(&path)
                .map_err(|error| io::Error::new(error.kind(), format!("{} ({error})", path.display())))?;
            Some(Cow::Owned(String::from_utf8(bytes).unwrap_or_else(|error| {
                String::from_utf8_lossy(error.as_bytes()).into_owned()
            })))
        }
    })
}

struct ProviderVisitor;

impl<'de> Visitor<'de> for ProviderVisitor {
    type Value = Provider;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PROVIDER_EXPECTED)
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        self.visit_string(value.to_owned())
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(Provider {
            sources: Vec::new(),
            fallback: Some(value),
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let (mut source, mut provider): (Option<(ValueSource, String)>, _) = (None, Provider::default());
        while let Some(key) = map.next_key()? {
            let kind = match key {
                Key::OrElse => {
                    provider = map.next_value()?;
                    continue;
                }
                Key::GradleProperty => ValueSource::GradleProperty,
                Key::SystemProperty => ValueSource::SystemProperty,
                Key::EnvironmentVariable => ValueSource::EnvironmentVariable,
                Key::FileContents => ValueSource::FileContents,
            };
            if source.replace((kind, map.next_value()?)).is_some() {
                return Err(de::Error::custom(PROVIDER_SOURCES));
            }
        }
        let Some(source) = source else {
            return Err(de::Error::custom(PROVIDER_SOURCES));
        };
        provider.sources.push(source);
        Ok(provider)
    }
}

impl<'de> Deserialize<'de> for Provider {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ProviderVisitor)
    }
}

impl<'de> Deserialize<'de> for MainClass {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Provider::deserialize(deserializer).map(Self::Declared)
    }
}
