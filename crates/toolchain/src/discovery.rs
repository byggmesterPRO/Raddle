use std::{
    env,
    path::{Path, PathBuf},
};

use itertools::Itertools;

use super::{
    config::{
        ASDF_DIRECTORY, ASDF_JAVA, ASDF_VARIABLE, AUTO_DETECT_PROPERTY, AUTO_DOWNLOAD_PROPERTY, EMBEDDED_JRE,
        FROM_ENV_PROPERTY, IDEA_JDKS_PROPERTY, JABBA_JAVA, JABBA_VARIABLE, JAVA_HOME, LIST_SEPARATOR, PATH_VARIABLE,
        PATHS_PROPERTY, PROVISIONED_DIRECTORY, PROVISIONED_MARKER, SDKMAN_DIRECTORY, SDKMAN_JAVA, SDKMAN_VARIABLE,
        TRUE,
    },
    environment::Environment,
    installation::{JavaTool, Toolchain, binary, executable},
    system::{self, children},
};

pub(crate) fn current(environment: &impl Environment) -> Option<PathBuf> {
    let home = environment
        .variable(JAVA_HOME)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::split_paths(&environment.variable(PATH_VARIABLE)?)
                .map(|dir| executable(&dir, JavaTool::Javac.into()))
                .find(|javac| javac.is_file())
                .and_then(|javac| dunce::canonicalize(javac).ok())
                .and_then(|javac| Some(javac.parent()?.parent()?.to_path_buf()))
        })?;
    Some(dunce::canonicalize(&home).unwrap_or(home))
}

pub(crate) fn enabled(environment: &impl Environment, property: &str) -> bool {
    environment
        .property(property)
        .is_none_or(|value| value.eq_ignore_ascii_case(TRUE))
}

pub(crate) fn installations(environment: &impl Environment, current: Option<&Path>) -> Vec<Toolchain> {
    locations(environment)
        .filter_map(located)
        .filter(|home| current != Some(home.as_path()))
        .sorted_unstable()
        .dedup()
        .map(Toolchain::probe)
        .collect()
}

fn locations(environment: &impl Environment) -> impl Iterator<Item = PathBuf> {
    let from_env = listed(environment, FROM_ENV_PROPERTY).filter_map(move |name| {
        let value = environment.variable(name.trim())?;
        let path = value.to_str()?.trim();
        (!path.is_empty()).then(|| PathBuf::from(path))
    });
    let java_home = environment
        .variable(JAVA_HOME)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    let paths = listed(environment, PATHS_PROPERTY)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from);
    let detect = enabled(environment, AUTO_DETECT_PROPERTY);
    let provisioned = environment
        .gradle_user_home()
        .filter(|_| detect || enabled(environment, AUTO_DOWNLOAD_PROPERTY))
        .into_iter()
        .flat_map(|home| children(&home.join(PROVISIONED_DIRECTORY)))
        .filter(|location| location.join(PROVISIONED_MARKER).exists())
        .map(system::provisioned);
    let detected = detect.then(|| detected(environment)).into_iter().flatten();
    from_env
        .chain(java_home)
        .chain(paths)
        .chain(provisioned)
        .chain(detected)
}

fn listed<'e>(environment: &'e impl Environment, property: &'static str) -> impl Iterator<Item = &'e str> {
    environment.property(property).unwrap_or_default().split(LIST_SEPARATOR)
}

fn detected(environment: &impl Environment) -> impl Iterator<Item = PathBuf> {
    let home = environment.user_home();
    let under = |variable: &str, default: &str| {
        environment
            .variable(variable)
            .map(PathBuf::from)
            .or_else(|| Some(home.as_ref()?.join(default)))
    };
    let roots = [
        under(ASDF_VARIABLE, ASDF_DIRECTORY).map(|dir| dir.join(ASDF_JAVA)),
        environment
            .property(IDEA_JDKS_PROPERTY)
            .map(PathBuf::from)
            .or_else(|| Some(home.as_ref()?.join(system::intellij_directory()))),
        environment
            .variable(JABBA_VARIABLE)
            .map(|dir| PathBuf::from(dir).join(JABBA_JAVA)),
        under(SDKMAN_VARIABLE, SDKMAN_DIRECTORY).map(|dir| dir.join(SDKMAN_JAVA)),
    ];
    roots
        .into_iter()
        .flatten()
        .flat_map(|root| children(&root))
        .chain(environment.system_homes())
}

fn located(location: PathBuf) -> Option<PathBuf> {
    let home = dunce::canonicalize(Some(location).filter(|location| location.is_dir())?).ok()?;
    let jre = home.join(EMBEDDED_JRE);
    let home = match system::bundle(&home) {
        Some(bundle) => bundle,
        None if !has_java(&home) && has_java(&jre) => jre,
        None => home,
    };
    let enclosing = home
        .parent()
        .filter(|parent| {
            home.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(EMBEDDED_JRE))
                && has_java(parent)
        })
        .map(Path::to_path_buf);
    let home = enclosing.unwrap_or(home);
    has_java(&home).then_some(home)
}

fn has_java(home: &Path) -> bool {
    binary(home, JavaTool::Java.into()).exists()
}
