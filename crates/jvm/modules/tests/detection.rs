use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
};

use itertools::Itertools;
use raddle_java_modules::{inferred, is_module_source};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};
use zip::{ZipWriter, write::SimpleFileOptions};

const ENTRIES: &str = indoc! {"
    --- classes/module-info.class
    --- flat/a/A.class
    --- src/main/java/module-info.java
    module app {}
    --- src/test/java/AppTest.java
    class AppTest {}
"};

const JARS: [(&str, &[(&str, &str)]); 6] = [
    (
        "automatic.jar",
        &[(
            "META-INF/MANIFEST.MF",
            "Manifest-Version: 1.0\r\nAutomatic-Module-Name: lib.automatic\r\n\r\n",
        )],
    ),
    ("named.jar", &[("module-info.class", "")]),
    (
        "released.jar",
        &[
            (
                "META-INF/MANIFEST.MF",
                "Manifest-Version: 1.0\r\nMulti-Release: TRUE\r\n\r\n",
            ),
            ("META-INF/versions/11/module-info.class", ""),
        ],
    ),
    ("unreleased.jar", &[("META-INF/versions/11/module-info.class", "")]),
    ("plain.jar", &[("a/A.class", "")]),
    (
        "folded.jar",
        &[(
            "META-INF/MANIFEST.MF",
            "Manifest-Version: 1.0\r\nClass-Path: a.jar\r\n Automatic-Module-Name: no\r\n\r\nName: a/\r\nAutomatic-Module-Name: no\r\n",
        )],
    ),
];

fn archive(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).expect("archive is created"));
    entries.iter().for_each(|(name, text)| {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("entry starts");
        zip.write_all(text.as_bytes()).expect("entry is written");
    });
    zip.finish().expect("archive is finished");
}

fn names(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.file_name().unwrap_or_default().to_string_lossy())
        .join(" ")
}

#[test]
fn module_path_is_inferred_like_gradle() {
    let dir = unpack(ENTRIES).expect("fixture unpacks");
    JARS.iter()
        .for_each(|(name, entries)| archive(&dir.path().join(name), entries));
    let entries = || {
        ["classes", "flat"]
            .into_iter()
            .chain(JARS.iter().map(|(name, _)| *name))
            .chain(["missing.jar"])
            .map(|name| dir.path().join(name))
            .collect()
    };
    let [main, test] = ["src/main/java", "src/test/java"].map(|root| dir.path().join(root));
    let [classpath, module_path] = inferred(true, entries());
    let [uninferred, nothing] = inferred(false, entries());
    let out = [
        format!("module source: {}", is_module_source(true, [main.as_path()])),
        format!("test source: {}", is_module_source(true, [test.as_path()])),
        format!("not inferred: {}", is_module_source(false, [main.as_path()])),
        format!("classpath: [{}]", names(&classpath)),
        format!("module path: [{}]", names(&module_path)),
        format!("uninferred classpath: [{}]", names(&uninferred)),
        format!("uninferred module path: [{}]", names(&nothing)),
    ];
    assert_fixture_snapshot!(ENTRIES, out.join("\n"));
}
