use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

use super::{
    Feature, LoadError, LoadErrorKind, Plugin, Provider,
    config::{
        APPLICATION_EXTENSION, CLEAN_RULE_PREFIX, GRADLE_PLUGIN_EXTENSION, JAVA_PLATFORM_EXTENSION, PLATFORM_RUNTIME,
    },
    dependencies::{ConfigurationFile, DependencyNotation},
    error::Source,
    extension,
    file::{ApplicationFile, GradlePluginFile, JavaPlatformFile, PublishingFile, TaskFile, distribute},
    name::{Configuration, Name, Task},
};

pub type TaskFiles = BTreeMap<Name<Task>, TaskFile>;

pub type ConfigurationFiles = BTreeMap<Name<Configuration>, ConfigurationFile>;

type Declarations = BTreeMap<Spanned<String>, Vec<DependencyNotation>>;

#[derive(Deserialize)]
struct Fragment {
    #[serde(default)]
    tasks: TaskFiles,
    #[serde(default)]
    configurations: ConfigurationFiles,
}

const fn fragment(plugin: Plugin) -> &'static str {
    match plugin {
        Plugin::Base => include_str!("plugins/base.toml"),
        Plugin::JvmEcosystem => include_str!("plugins/jvm-ecosystem.toml"),
        Plugin::Java => include_str!("plugins/java.toml"),
        Plugin::JavaLibrary => include_str!("plugins/java-library.toml"),
        Plugin::JavaPlatform => include_str!("plugins/java-platform.toml"),
        Plugin::JavaGradle => include_str!("plugins/java-gradle-plugin.toml"),
        Plugin::Distribution => include_str!("plugins/distribution.toml"),
        Plugin::Application => include_str!("plugins/application.toml"),
        Plugin::War => include_str!("plugins/war.toml"),
        Plugin::Ear => include_str!("plugins/ear.toml"),
        Plugin::Publishing | Plugin::MavenPublish | Plugin::IvyPublish | Plugin::Signing => "",
    }
}

const fn feature(feature: Feature) -> &'static str {
    match feature {
        Feature::JavadocJar => include_str!("plugins/javadoc-jar.toml"),
        Feature::SourcesJar => include_str!("plugins/sources-jar.toml"),
    }
}

pub fn apply(
    (plugins, features): (&[Plugin], impl Iterator<Item = Feature>),
    tasks: TaskFiles,
    configurations: ConfigurationFiles,
) -> Result<(TaskFiles, ConfigurationFiles), Name<Task>> {
    let (mut applied, mut configured) = (TaskFiles::new(), ConfigurationFiles::new());
    let fragments = plugins.iter().map(|&plugin| fragment(plugin));
    fragments.chain(features.map(feature)).for_each(|text| {
        let fragment: Fragment = toml::from_str(text).expect("built-in plugins are valid build fragments");
        merge(&mut configured, fragment.configurations, ConfigurationFile::configure);
        merge(&mut applied, fragment.tasks, TaskFile::configure);
    });
    let (retyped, tasks): (TaskFiles, TaskFiles) = tasks
        .into_iter()
        .partition(|(name, task)| task.declares_type() && applied.contains_key(name));
    if let Some((name, _)) = retyped.into_iter().next() {
        return Err(name);
    }
    merge(&mut configured, configurations, ConfigurationFile::configure);
    merge(&mut applied, tasks, TaskFile::configure);
    Ok((applied, configured))
}

pub fn application(
    declared: Option<Spanned<ApplicationFile>>,
    plugins: &[Plugin],
    (tasks, project): (&mut TaskFiles, (&str, Option<&str>)),
    source: Source,
) -> Result<(Source, Option<Provider>), LoadError> {
    match (declared, plugins.contains(&Plugin::Application)) {
        (Some(declared), false) => Err(extension(APPLICATION_EXTENSION, declared.span(), source)),
        (declared, _) => conventions(plugins, (tasks, project), declared.map(Spanned::into_inner))
            .map(|main_class| (source, main_class)),
    }
}

pub fn platform(
    declared: Option<Spanned<JavaPlatformFile>>,
    plugins: &[Plugin],
    (configurations, dependencies): (&ConfigurationFiles, &Declarations),
    source: Source,
) -> Result<Source, LoadError> {
    let applied = plugins.contains(&Plugin::JavaPlatform);
    match declared {
        Some(declared) if !applied => Err(extension(JAVA_PLATFORM_EXTENSION, declared.span(), source)),
        Some(declared) if declared.get_ref().allows_dependencies() => Ok(source),
        _ if !applied => Ok(source),
        _ => match declaring(PLATFORM_RUNTIME, (configurations, dependencies), &mut Vec::new()) {
            Some(name) => Err(LoadErrorKind::PlatformDependencies(name.to_owned()).into()),
            None => Ok(source),
        },
    }
}

pub fn gradle_plugin(
    declared: Option<Spanned<GradlePluginFile>>,
    plugins: &[Plugin],
    (tasks, publishing): (&mut TaskFiles, Option<PublishingFile>),
    source: Source,
) -> Result<(Source, Option<PublishingFile>), LoadError> {
    match (declared, plugins.contains(&Plugin::JavaGradle)) {
        (Some(declared), false) => Err(extension(GRADLE_PLUGIN_EXTENSION, declared.span(), source)),
        (None, false) => Ok((source, publishing)),
        (declared, true) => declared
            .map_or_default(Spanned::into_inner)
            .configure(tasks, (publishing, plugins.contains(&Plugin::MavenPublish)))
            .map(|publishing| (source, publishing)),
    }
}

fn declaring<'c>(
    name: &'c str,
    (configurations, dependencies): (&'c ConfigurationFiles, &Declarations),
    visited: &mut Vec<&'c str>,
) -> Option<&'c str> {
    if visited.contains(&name) {
        return None;
    }
    visited.push(name);
    if dependencies
        .iter()
        .any(|(declared, list)| declared.get_ref() == name && !list.is_empty())
    {
        return Some(name);
    }
    configurations
        .get(name)?
        .parents()
        .find_map(|parent| declaring(parent, (configurations, dependencies), visited))
}

pub fn conventions(
    plugins: &[Plugin],
    (tasks, (project, description)): (&mut TaskFiles, (&str, Option<&str>)),
    application: Option<ApplicationFile>,
) -> Result<Option<Provider>, LoadError> {
    if plugins.contains(&Plugin::War) {
        tasks.values_mut().for_each(TaskFile::war_conventions);
    }
    if plugins.contains(&Plugin::Ear) {
        TaskFile::ear_conventions(tasks, (project, description), plugins.contains(&Plugin::Java));
    }
    if plugins.contains(&Plugin::Application) {
        application.unwrap_or_default().configure(tasks, project)
    } else if plugins.contains(&Plugin::Distribution) {
        distribute(tasks, project, None).map(|()| None)
    } else {
        Ok(None)
    }
}

fn merge<K: Ord, V>(into: &mut BTreeMap<K, V>, values: BTreeMap<K, V>, configure: impl Fn(V, V) -> V) {
    values.into_iter().for_each(|(name, value)| {
        let value = match into.remove(&name) {
            Some(base) => configure(base, value),
            None => value,
        };
        into.insert(name, value);
    });
}

pub fn clean_rule(target: &str) -> Option<String> {
    let mut chars = target.chars();
    let first = chars.next()?;
    let mut upper = first.to_uppercase();
    let capital = upper
        .next()
        .filter(|capital| upper.next().is_none() && !capital.is_lowercase())?;
    capital
        .to_lowercase()
        .eq([first])
        .then(|| format!("{CLEAN_RULE_PREFIX}{capital}{}", chars.as_str()))
}

#[cfg(test)]
mod tests {
    use strum::IntoEnumIterator;

    use super::{Feature, Fragment, Plugin, clean_rule, feature, fragment};

    #[test]
    fn built_in_plugins_parse() {
        assert!(Plugin::iter().all(|plugin| {
            toml::from_str::<Fragment>(fragment(plugin)).is_ok_and(|parsed| {
                matches!(
                    plugin,
                    Plugin::JvmEcosystem
                        | Plugin::JavaLibrary
                        | Plugin::JavaPlatform
                        | Plugin::Publishing
                        | Plugin::MavenPublish
                        | Plugin::IvyPublish
                        | Plugin::Signing
                ) || !parsed.tasks.is_empty()
            })
        }));
        assert!(
            [Feature::JavadocJar, Feature::SourcesJar]
                .into_iter()
                .all(|built| toml::from_str::<Fragment>(feature(built)).is_ok_and(|parsed| !parsed.tasks.is_empty()))
        );
    }

    #[test]
    fn clean_rule_names_follow_gradle() {
        assert_eq!(
            ["jar", "Jar", "compileJava", "1x", ""].map(clean_rule),
            [
                Some("cleanJar".to_owned()),
                None,
                Some("cleanCompileJava".to_owned()),
                Some("clean1x".to_owned()),
                None
            ]
        );
    }
}
