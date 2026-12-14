use std::{
    collections::BTreeMap,
    iter,
    path::{Path as FsPath, PathBuf},
};

use super::{Projects, config};

#[derive(Debug)]
pub enum Input<'a> {
    InitScripts(&'a [PathBuf]),
    UserHome(Option<&'a FsPath>),
    ProjectProperties(&'a BTreeMap<String, String>),
    SystemProperties(&'static str, &'a BTreeMap<String, String>),
    EnvironmentVariables(&'static str, &'a BTreeMap<String, String>),
    File(PathBuf),
}

impl Projects {
    pub(super) fn configuration_files<'a>(&'a self, home: Option<&'a FsPath>) -> impl Iterator<Item = PathBuf> {
        let roots = iter::once(Self::ROOT).chain(self.included.iter().map(|&(root, _)| root));
        home.into_iter()
            .map(|home| home.join(config::PROPERTIES_FILE))
            .chain(roots.map(|root| self.dir[root].join(config::SETTINGS_FILE)))
            .chain(iter::once_with(|| self.dir[Self::ROOT].join(config::CATALOG_FILE)))
            .chain(
                self.dir
                    .iter()
                    .flat_map(|dir| [config::PROPERTIES_FILE, config::BUILD_FILE].map(|name| dir.join(name))),
            )
    }
}
