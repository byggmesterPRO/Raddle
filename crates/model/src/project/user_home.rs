use std::{
    env,
    ffi::OsString,
    path::{Path as FsPath, PathBuf},
};

use super::{
    Property,
    config::{USER_HOME, USER_HOME_ENV, USER_HOME_PROPERTY},
};

#[must_use]
pub fn user_home(flag: Option<&FsPath>, system: &[Property]) -> Option<PathBuf> {
    resolved(flag, system, env::var_os(USER_HOME_ENV), env::home_dir())
}

fn resolved(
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

    use super::resolved;

    #[test]
    fn user_home_follows_gradle_precedence() {
        let system = [("gradle.user.home".to_owned(), "system".to_owned())];
        let environment = || Some(OsString::from("environment"));
        let home = || Some(PathBuf::from("home"));
        assert_eq!(
            [
                resolved(Some(Path::new("flag")), &system, environment(), home()),
                resolved(None, &system, environment(), home()),
                resolved(None, &[], environment(), home()),
                resolved(None, &[], None, home()),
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
