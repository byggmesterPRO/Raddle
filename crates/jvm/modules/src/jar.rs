use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use zip::ZipArchive;

use super::config::{
    ATTRIBUTE_SEPARATOR, AUTOMATIC_MODULE_NAME_ATTRIBUTE, CONTINUATION, ENTRY_SEPARATOR, MANIFEST,
    MODULE_INFO_CLASS_FILE, MULTI_RELEASE_ATTRIBUTE, TRUE, VERSIONS_DIRECTORY,
};

pub(crate) fn is_module(jar: &Path, manifest: &mut Vec<u8>) -> bool {
    let Some(mut archive) = File::open(jar)
        .ok()
        .and_then(|file| ZipArchive::new(BufReader::new(file)).ok())
    else {
        return false;
    };
    manifest.clear();
    if let Ok(mut entry) = archive.by_name(MANIFEST)
        && entry.read_to_end(manifest).is_err()
    {
        manifest.clear();
    }
    let text = String::from_utf8_lossy(manifest);
    if attribute(&text, AUTOMATIC_MODULE_NAME_ATTRIBUTE).is_some() {
        return true;
    }
    let multi_release =
        attribute(&text, MULTI_RELEASE_ATTRIBUTE).is_some_and(|value| value.eq_ignore_ascii_case(TRUE));
    archive
        .file_names_raw()
        .any(|name| name == MODULE_INFO_CLASS_FILE.as_bytes() || multi_release && versioned(name))
}

fn attribute<'m>(manifest: &'m str, name: &str) -> Option<&'m str> {
    manifest
        .lines()
        .take_while(|line| !line.is_empty())
        .filter(|line| !line.starts_with(CONTINUATION))
        .filter_map(|line| line.split_once(ATTRIBUTE_SEPARATOR))
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(value))
}

fn versioned(name: &[u8]) -> bool {
    name.strip_prefix(VERSIONS_DIRECTORY.as_bytes())
        .and_then(|name| name.strip_suffix(MODULE_INFO_CLASS_FILE.as_bytes()))
        .and_then(|name| name.strip_suffix(&[ENTRY_SEPARATOR]))
        .is_some_and(|version| !version.is_empty() && version.iter().all(u8::is_ascii_digit))
}
