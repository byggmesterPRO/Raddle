use std::{
    borrow::Cow,
    collections::BTreeMap,
    env, fmt, fs, io,
    ops::Bound,
};

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};

use super::{
    Build, ProjectId, Projects, Scope, TaskId,
    config::{PROVIDER_EXPECTED, PROVIDER_SOURCES, SYSTEM_PROPERTY_PREFIX},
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
    pub fn or_null<'a>(&'a self, build: &'a Build, task: TaskId) -> io::Result<Option<Cow<'a, str>>> {
        let project = build.tasks().project(task);
        match self {
            Self::Absent => Ok(None),
            Self::Application => build
                .projects()
                .main_class(project)
                .map_or(Ok(None), |provider| provider.or_null(build, project)),
            Self::Declared(provider) => provider.or_null(build, project),
        }
    }
}

impl Provider {
    fn or_null<'a>(&'a self, build: &'a Build, project: ProjectId) -> io::Result<Option<Cow<'a, str>>> {
        self.sources
            .iter()
            .rev()
            .map(|source| obtain(build, project, source))
            .find_map(Result::transpose)
            .transpose()
            .map(|value| value.or_else(|| self.fallback.as_deref().map(Cow::Borrowed)))
    }
}

fn obtain<'a>(
    build: &'a Build,
    project: ProjectId,
    (source, name): &'a (ValueSource, String),
) -> io::Result<Option<Cow<'a, str>>> {
    let (projects, properties) = (build.projects(), build.properties());
    Ok(match source {
        ValueSource::GradleProperty => properties
            .get(Scope::Gradle(projects.build_root(project)), name)
            .map(Cow::Borrowed),
        ValueSource::SystemProperty => properties
            .get(Scope::System, name)
            .or_else(|| {
                properties
                    .gradle_layers(Projects::ROOT)
                    .find_map(|layer| system_property(layer, name))
            })
            .map(Cow::Borrowed),
        ValueSource::EnvironmentVariable => env::var_os(name).map(|value| {
            Cow::Owned(
                value
                    .into_string()
                    .unwrap_or_else(|value| value.to_string_lossy().into_owned()),
            )
        }),
        ValueSource::FileContents => {
            let path = projects.dir(project).join(name);
            if !path.is_file() {
                return Ok(None);
            }
            let bytes = fs::read(&path)
                .map_err(|error| io::Error::new(error.kind(), format!("{} ({error})", path.display())))?;
            Some(Cow::Owned(
                String::from_utf8(bytes).unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
            ))
        }
    })
}

fn system_property<'a>(layer: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    layer
        .range::<str, _>((Bound::Included(SYSTEM_PROPERTY_PREFIX), Bound::Unbounded))
        .map_while(|(key, value)| Some((key.strip_prefix(SYSTEM_PROPERTY_PREFIX)?, value)))
        .find_map(|(key, value)| (key == name).then_some(value.as_str()))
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
