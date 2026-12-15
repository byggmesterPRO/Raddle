use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs, iter, mem,
    path::{Path as FsPath, PathBuf},
};

use serde::Deserialize;
use toml::Spanned;

use super::{
    BuildFile, Declaration, DependencyFile, JavaFile, LoadError, LoadErrorKind, Plugin, Property, Source,
    StartParameter, apply,
    config::{INIT_DIR, INIT_FILE, SCRIPT_EXTENSION, USER_HOME, USER_HOME_ENV, USER_HOME_PROPERTY},
    dependencies::RepositoryFile,
    duplicate,
    plugins::{self, BaseFile, applying},
    read, resolved,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InitFile {
    #[serde(default)]
    allprojects: Allprojects,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Allprojects {
    #[serde(default)]
    plugins: Vec<Spanned<String>>,
    #[serde(default)]
    repositories: Vec<RepositoryFile>,
    #[serde(default)]
    properties: BTreeMap<String, String>,
}

type Executed = (PathBuf, (Source, InitFile));

#[derive(Debug, Default)]
pub struct Init {
    plugins: Vec<(Source, Vec<Spanned<String>>)>,
    repositories: Vec<RepositoryFile>,
    properties: BTreeMap<String, String>,
    scripts: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct Loaded {
    plugins: Vec<Plugin>,
    repositories: Vec<RepositoryFile>,
    properties: BTreeMap<String, String>,
    scripts: Vec<PathBuf>,
}

impl Init {
    pub fn execute(current: &FsPath, start: &StartParameter) -> Result<Self, LoadError> {
        let (scripts, home) = start.init();
        let explicit: Vec<PathBuf> = scripts.iter().map(|script| resolved(current, script)).collect();
        explicit.iter().try_for_each(|script| validated(script))?;
        explicit
            .into_iter()
            .map(explicit_script)
            .chain(home.into_iter().flat_map(home_scripts).filter_map(|script| {
                read::<InitFile>(&script)
                    .map(|read| read.map(|read| (script, read)))
                    .transpose()
            }))
            .try_fold(Self::default(), |init, script| {
                script.map(|script| init.executed(script))
            })
    }

    fn executed(mut self, (script, (source, file)): Executed) -> Self {
        let Allprojects {
            plugins,
            repositories,
            properties,
        } = file.allprojects;
        if !plugins.is_empty() {
            self.plugins.push((source, plugins));
        }
        self.repositories.extend(repositories);
        self.properties.extend(properties);
        self.scripts.push(script);
        self
    }

    pub fn loaded(self) -> Result<Loaded, LoadError> {
        let Self {
            plugins,
            repositories,
            properties,
            scripts,
        } = self;
        let plugins = plugins
            .into_iter()
            .try_fold(Vec::new(), |applied, (source, requests)| {
                requests
                    .into_iter()
                    .try_fold(applied, |applied, request| {
                        plugins::applied(request).map(|plugin| applying(applied, plugin))
                    })
                    .map_err(|(rejected, span)| LoadError::from(rejected.into_error(source, span)))
            })?;
        Ok(Loaded {
            plugins,
            repositories,
            properties,
            scripts,
        })
    }
}

impl Loaded {
    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn bare(&self, name: &str) -> Result<Declaration, LoadError> {
        let BuildFile {
            tasks, configurations, ..
        } = BuildFile::default();
        let (mut tasks, configurations) =
            apply::apply((&self.plugins[..], iter::empty()), tasks, configurations).map_err(duplicate)?;
        let main_class = apply::conventions(&self.plugins, (&mut tasks, (name, None)), None)?;
        let dependencies = DependencyFile {
            configurations,
            ..DependencyFile::default()
        };
        let base = self
            .plugins
            .contains(&Plugin::Base)
            .then(|| (BaseFile::default(), JavaFile::default()));
        Ok((
            ((Vec::new(), main_class), Vec::new()),
            (self.plugins().to_vec(), base),
            None,
            tasks,
            (dependencies, None),
        ))
    }

    pub fn repositories(&self) -> &[RepositoryFile] {
        &self.repositories
    }

    pub fn take_applied(&mut self) -> (BTreeMap<String, String>, Vec<PathBuf>) {
        (mem::take(&mut self.properties), mem::take(&mut self.scripts))
    }
}

fn validated(script: &FsPath) -> Result<(), LoadError> {
    if script.is_file() {
        Ok(())
    } else if script.exists() {
        Err(LoadErrorKind::InitScriptNotFile(script.to_path_buf()).into())
    } else {
        Err(LoadErrorKind::MissingInitScript(script.to_path_buf()).into())
    }
}

fn explicit_script(script: PathBuf) -> Result<Executed, LoadError> {
    match read::<InitFile>(&script)? {
        Some(read) => Ok((script, read)),
        None => Err(LoadErrorKind::MissingInitScript(script).into()),
    }
}

fn home_scripts(home: &FsPath) -> impl Iterator<Item = PathBuf> {
    let script = home.join(INIT_FILE);
    let mut found: Vec<PathBuf> = fs::read_dir(home.join(INIT_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.as_encoded_bytes().ends_with(SCRIPT_EXTENSION.as_bytes()))
        })
        .collect();
    found.sort_unstable();
    script.is_file().then_some(script).into_iter().chain(found)
}

#[must_use]
pub fn user_home(flag: Option<&FsPath>, system: &[Property]) -> Option<PathBuf> {
    located(flag, system, env::var_os(USER_HOME_ENV), env::home_dir())
}

fn located(
    flag: Option<&FsPath>,
    system: &[Property],
    environment: Option<OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    flag.map(FsPath::to_path_buf)
        .or_else(|| {
            system
                .iter()
                .rfind(|(name, _)| name == USER_HOME_PROPERTY)
                .map(|(_, value)| PathBuf::from(value))
        })
        .or_else(|| environment.map(PathBuf::from))
        .or_else(|| home.map(|home| home.join(USER_HOME)))
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };

    use super::located;

    #[test]
    fn user_home_follows_gradle_precedence() {
        let system = [("gradle.user.home".to_owned(), "system".to_owned())];
        let environment = || Some(OsString::from("environment"));
        let home = || Some(PathBuf::from("home"));
        assert_eq!(
            [
                located(Some(Path::new("flag")), &system, environment(), home()),
                located(None, &system, environment(), home()),
                located(None, &[], environment(), home()),
                located(None, &[], None, home()),
            ],
            [
                Some(PathBuf::from("flag")),
                Some(PathBuf::from("system")),
                Some(PathBuf::from("environment")),
                Some(PathBuf::from("home").join(".gradle")),
            ]
        );
    }
}
