use std::{fs, path::Path};

use zip::ZipArchive;

pub fn zipped(archive: &Path) -> String {
    let mut zip = ZipArchive::new(fs::File::open(archive).expect("archive opens")).expect("archive reads");
    (0..zip.len())
        .map(|index| {
            let file = zip.by_index(index).expect("entry reads");
            format!(
                "{} {:o}",
                file.name().expect("entry name reads"),
                file.unix_mode().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn tarred(archive: &Path) -> String {
    let mut tar = tar::Archive::new(fs::File::open(archive).expect("archive opens"));
    tar.entries()
        .expect("archive reads")
        .map(|entry| {
            let entry = entry.expect("entry reads");
            let header = entry.header();
            format!(
                "{} {:o} {}",
                String::from_utf8_lossy(&entry.path_bytes()),
                header.mode().unwrap_or_default(),
                header.mtime().unwrap_or_default(),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
