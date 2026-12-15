use std::path::{Component, Path as FsPath, PathBuf};

use serde::Deserialize;

use super::{
    Include, Layout, LoadError, LoadErrorKind, Name, Path, PluginManagementFile, Project,
    config::{BUILD_FILE, BUILD_SRC, SETTINGS_FILE},
    name::{self, NameError},
    read,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SettingsFile {
    name: Option<Name<Project>>,
    #[serde(default)]
    include: Vec<Include>,
    #[serde(default)]
    include_build: Vec<IncludedBuildFile>,
    #[serde(default)]
    plugin_management: PluginManagementFile,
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

pub fn layout(start: &FsPath) -> Result<(Layout, PluginManagementFile), LoadError> {
    let root = start
        .ancestors()
        .find(|dir| dir.join(SETTINGS_FILE).is_file())
        .unwrap_or(start);
    let settings = read::<SettingsFile>(&root.join(SETTINGS_FILE))?;
    if settings.is_none() && !root.join(BUILD_FILE).is_file() {
        return Err(LoadErrorKind::NoBuild {
            dir: start.to_path_buf(),
        }
        .into());
    }
    let (source, settings) = settings.map_or_default(|(source, settings)| (Some(source), settings));
    let SettingsFile {
        name,
        include,
        include_build,
        plugin_management,
    } = settings;
    let management = match source {
        Some(source) => plugin_management
            .checked(root)
            .map_err(|(rejected, span)| rejected.into_error(source, span))?,
        None => plugin_management,
    };
    let main = (Path::ROOT, root.to_path_buf(), root_name(root, name)?, include);
    let registered = include_build
        .into_iter()
        .try_fold(Vec::new(), |builds, file| register(root, builds, file))?;
    let included = registered
        .into_iter()
        .map(|(path, dir)| {
            let settings = read::<SettingsFile>(&dir.join(SETTINGS_FILE))?;
            let SettingsFile { name, include, .. } = settings.map_or_default(|(_, settings)| settings);
            let name = root_name(&dir, name)?;
            Ok((path, dir, name, include))
        })
        .collect::<Result<_, LoadError>>()?;
    Ok((Layout::new(main, included)?, management))
}

fn register(root: &FsPath, mut builds: Registered, file: IncludedBuildFile) -> Result<Registered, LoadError> {
    let (dir, name) = match file {
        IncludedBuildFile::Dir(dir) => (dir, None),
        IncludedBuildFile::Configured(ConfiguredBuildFile { path, name }) => (path, name),
    };
    let dir = resolved(root, &dir);
    if dir == root || builds.iter().any(|(_, known)| *known == dir) {
        return Ok(builds);
    }
    let name = name.unwrap_or_else(|| file_name(&dir));
    if name == BUILD_SRC {
        return Err(NameError::ReservedBuild(dir.display().to_string()).into());
    }
    let path = Path::ROOT.child(&name);
    if let Some(same) = builds.iter().position(|(known, _)| *known == path) {
        let (dir, existing) = (dir.display().to_string(), builds[same].1.display().to_string());
        return Err(NameError::SamePath {
            dir,
            path: path.to_string(),
            existing,
        }
        .into());
    }
    if !dir.exists() {
        return Err(NameError::MissingBuild(dir.display().to_string()).into());
    }
    if !dir.is_dir() {
        return Err(NameError::BuildNotDirectory(dir.display().to_string()).into());
    }
    builds.push((path, dir));
    Ok(builds)
}

type Registered = Vec<(Path, PathBuf)>;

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
    dir.file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

pub fn resolved(current: &FsPath, script: &FsPath) -> PathBuf {
    current
        .join(script)
        .components()
        .fold(PathBuf::new(), |mut normal, component| {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    normal.pop();
                }
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => normal.push(component),
            }
            normal
        })
}
