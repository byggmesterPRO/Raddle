use std::path::{Path as FsPath, PathBuf};

use serde::Deserialize;

use super::{
    Include, IncludedBuildError, LoadError, Name, Path, Project,
    config::{BUILD_SRC, SETTINGS_FILE},
    name,
    project::Definition,
    read, resolved,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SettingsFile {
    name: Option<Name<Project>>,
    #[serde(default)]
    include: Vec<Include>,
    #[serde(default)]
    include_build: Vec<IncludedBuildFile>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum IncludedBuildFile {
    Dir(PathBuf),
    Configured(ConfiguredBuildFile),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfiguredBuildFile {
    path: PathBuf,
    name: Option<String>,
}

pub fn definitions(root: &FsPath, settings: SettingsFile) -> Result<Vec<Definition>, LoadError> {
    let SettingsFile {
        name,
        include,
        include_build,
    } = settings;
    let main = (Path::ROOT, root.to_path_buf(), root_name(root, name)?, paths(include));
    include_build.into_iter().try_fold(vec![main], |mut builds, file| {
        let (dir, name) = match file {
            IncludedBuildFile::Dir(dir) => (dir, None),
            IncludedBuildFile::Configured(ConfiguredBuildFile { path, name }) => (path, name),
        };
        let dir = resolved(root, &dir);
        if builds.iter().any(|(_, known, ..)| *known == dir) {
            return Ok(builds);
        }
        let name = name.unwrap_or_else(|| file_name(&dir));
        if name == BUILD_SRC {
            return Err(IncludedBuildError::ReservedName(dir).into());
        }
        let path = Path::ROOT.child(&name);
        if let Some((_, existing, ..)) = builds.iter().find(|(known, ..)| *known == path) {
            let existing = existing.to_path_buf();
            return Err(IncludedBuildError::SamePath { dir, path, existing }.into());
        }
        if !dir.exists() {
            return Err(IncludedBuildError::Missing(dir).into());
        }
        if !dir.is_dir() {
            return Err(IncludedBuildError::NotDirectory(dir).into());
        }
        let settings = read::<SettingsFile>(&dir.join(SETTINGS_FILE))?;
        let SettingsFile { name: project, include, .. } = settings.map_or_default(|(_, settings)| settings);
        let project = root_name(&dir, project)?;
        builds.push((path, dir, project, paths(include)));
        Ok(builds)
    })
}

fn root_name(dir: &FsPath, name: Option<Name<Project>>) -> Result<String, LoadError> {
    name.map_or_else(
        || {
            let name = file_name(dir);
            name::validate(&name, "project name").map(|()| name).map_err(Into::into)
        },
        |name| Ok(name.into_string()),
    )
}

fn file_name(dir: &FsPath) -> String {
    dir.file_name().map_or_default(|name| name.to_string_lossy().into_owned())
}

fn paths(include: Vec<Include>) -> Vec<Path> {
    include.into_iter().map(Into::into).collect()
}
