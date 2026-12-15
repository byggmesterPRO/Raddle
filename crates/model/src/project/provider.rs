use std::{borrow::Cow, env, fmt, fs};

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor, value::StrDeserializer},
};

use super::{
    Build, Scope, TaskId,
    config::{OR_ELSE, PROVIDER_EXPECTED, PROVIDER_SOURCES},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ValueSource {
    GradleProperty,
    SystemProperty,
    EnvironmentVariable,
    FileContents,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Provider {
    sources: Vec<(ValueSource, String)>,
    fallback: Option<String>,
}

impl Provider {
    #[must_use]
    pub fn or_null<'a>(&'a self, build: &'a Build, task: TaskId) -> Option<Cow<'a, str>> {
        let (projects, properties) = (build.projects(), build.properties());
        let project = build.tasks().project(task);
        self.sources
            .iter()
            .find_map(|(source, name)| match source {
                ValueSource::GradleProperty => properties
                    .get(Scope::Gradle(projects.build_root(project)), name)
                    .map(Cow::Borrowed),
                ValueSource::SystemProperty => properties.get(Scope::System, name).map(Cow::Borrowed),
                ValueSource::EnvironmentVariable => env::var_os(name).map(|value| {
                    Cow::Owned(
                        value
                            .into_string()
                            .unwrap_or_else(|value| value.to_string_lossy().into_owned()),
                    )
                }),
                ValueSource::FileContents => fs::read_to_string(projects.dir(project).join(name))
                    .ok()
                    .map(Cow::Owned),
            })
            .or_else(|| self.fallback.as_deref().map(Cow::Borrowed))
    }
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
        while let Some(key) = map.next_key::<String>()? {
            if key == OR_ELSE {
                provider = map.next_value()?;
            } else if source
                .replace((ValueSource::deserialize(StrDeserializer::<A::Error>::new(&key))?, map.next_value()?))
                .is_some()
            {
                return Err(de::Error::custom(PROVIDER_SOURCES));
            }
        }
        let Some(source) = source else {
            return Err(de::Error::custom(PROVIDER_SOURCES));
        };
        provider.sources.insert(0, source);
        Ok(provider)
    }
}

impl<'de> Deserialize<'de> for Provider {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ProviderVisitor)
    }
}
