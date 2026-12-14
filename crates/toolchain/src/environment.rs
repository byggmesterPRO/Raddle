use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::system;

pub trait Environment {
    fn property(&self, name: &str) -> Option<&str>;

    fn gradle_user_home(&self) -> Option<&Path>;

    fn variable(&self, name: &str) -> Option<OsString> {
        env::var_os(name)
    }

    fn user_home(&self) -> Option<PathBuf> {
        env::home_dir()
    }

    fn system_homes(&self) -> impl Iterator<Item = PathBuf> {
        system::homes()
    }
}
