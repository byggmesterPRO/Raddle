use std::path::{Path, PathBuf};

use glob::Pattern;
use raddle_deps::File as Root;
use raddle_java_modules::is_module_source;
use raddle_model::FilePattern;

use super::config::RECURSIVE;

pub fn source_root(root: &Root<'_>) -> Option<PathBuf> {
    match root {
        Root::Pattern(base, pattern) => root_of(base, pattern).filter(|root| !root.exists() || root.is_dir()),
        Root::Path(_) => None,
    }
}

pub fn is_module(infer_module_path: bool, roots: &[Root<'_>]) -> bool {
    infer_module_path
        && roots.iter().all(|root| source_root(root).is_some())
        && is_module_source(infer_module_path, roots.iter().filter_map(source_root))
}

pub fn module_roots(infer_module_path: bool, roots: &[Root<'_>]) -> Vec<PathBuf> {
    if !is_module(infer_module_path, roots) {
        return Vec::new();
    }
    roots.iter().filter_map(source_root).collect()
}

fn root_of(base: &Path, pattern: &FilePattern) -> Option<PathBuf> {
    let text = Path::new(pattern.as_ref());
    if pattern.is_path() {
        return Some(base.join(text));
    }
    let mut components = text.components().rev();
    let file = components.next()?.as_os_str();
    let recursive = components.next()?.as_os_str() == RECURSIVE && file != RECURSIVE;
    let root = components.rev().collect::<PathBuf>();
    let literal = root.components().all(|component| {
        let part = component.as_os_str().to_string_lossy();
        Pattern::escape(&part) == part
    });
    (recursive && literal).then(|| base.join(root))
}
