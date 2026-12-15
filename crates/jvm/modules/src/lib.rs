mod config;
mod jar;

use std::path::{Path, PathBuf};

use config::{JAR_SUFFIX, MODULE_INFO_CLASS_FILE, MODULE_INFO_SOURCE_FILE};

#[must_use]
pub fn is_module_source(infer_module_path: bool, roots: impl IntoIterator<Item = impl AsRef<Path>>) -> bool {
    infer_module_path
        && roots
            .into_iter()
            .any(|root| root.as_ref().join(MODULE_INFO_SOURCE_FILE).exists())
}

#[must_use]
pub fn inferred(module: bool, mut classpath: Vec<PathBuf>) -> [Vec<PathBuf>; 2] {
    if !module {
        return [classpath, Vec::new()];
    }
    let mut manifest = Vec::new();
    classpath.retain(|entry| entry.exists());
    let module_path = classpath
        .extract_if(.., |entry| is_module(entry, &mut manifest))
        .collect();
    [classpath, module_path]
}

fn is_module(file: &Path, manifest: &mut Vec<u8>) -> bool {
    if file.is_file() {
        file.as_os_str().as_encoded_bytes().ends_with(JAR_SUFFIX.as_bytes()) && jar::is_module(file, manifest)
    } else {
        file.join(MODULE_INFO_CLASS_FILE).exists()
    }
}
