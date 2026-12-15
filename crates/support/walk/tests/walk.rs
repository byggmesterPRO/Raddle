use std::{fs, path::Path};

use raddle_model::FilePattern;
use tempfile::TempDir;

fn tree() -> TempDir {
    let dir = tempfile::tempdir().expect("temporary directory");
    for file in ["a/b/X.java", "a/Y.java", "a/c.txt", ".raddle/Z.java", "d/e/f/W.java"] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().expect("parent")).expect("directories");
        fs::write(path, file).expect("file");
    }
    dir
}

fn listed(dir: &Path, text: &str) -> Vec<String> {
    let pattern = FilePattern::try_from(text.to_owned()).expect("valid pattern");
    let mut found = Vec::new();
    raddle_walk::files(dir, &pattern, &mut found).expect("walk");
    let mut names: Vec<String> = found
        .iter()
        .map(|(path, _)| {
            path.strip_prefix(dir)
                .expect("inside")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn globs_match_like_gradle_patterns() {
    let dir = tree();
    let dir = dir.path();
    assert_eq!(listed(dir, "a/**/*.java"), ["a/Y.java", "a/b/X.java"]);
    assert_eq!(listed(dir, "a/*.java"), ["a/Y.java"]);
    assert_eq!(listed(dir, "*/*/*/*.java"), ["d/e/f/W.java"]);
    assert_eq!(listed(dir, "**/*.java"), ["a/Y.java", "a/b/X.java", "d/e/f/W.java"]);
    assert_eq!(listed(dir, "a/?.txt"), ["a/c.txt"]);
}

#[test]
fn paths_name_a_file_or_every_file_below_a_directory() {
    let dir = tree();
    let dir = dir.path();
    assert_eq!(listed(dir, "a"), ["a/Y.java", "a/b/X.java", "a/c.txt"]);
    assert_eq!(listed(dir, "a/c.txt"), ["a/c.txt"]);
    assert_eq!(listed(dir, "missing"), [""; 0]);
    assert_eq!(listed(dir, "missing/**/*.java"), [""; 0]);
}

#[test]
fn listings_carry_the_stamp_a_lookup_would() {
    let dir = tree();
    let pattern = FilePattern::try_from("a/*.txt".to_owned()).expect("valid pattern");
    let mut found = Vec::new();
    raddle_walk::files(dir.path(), &pattern, &mut found).expect("walk");
    let metadata = fs::metadata(dir.path().join("a/c.txt")).expect("metadata");
    assert_eq!(found[0].1, raddle_walk::Stamp::of(&metadata).expect("stamp"));
}

#[test]
fn leading_segments_choose_the_directories_entered() {
    let dir = tree();
    let dir = dir.path();
    fs::create_dir_all(dir.join("x/src/q")).expect("directories");
    fs::write(dir.join("x/src/q/V.java"), "v").expect("file");
    fs::write(dir.join("x/V.java"), "v").expect("file");
    assert_eq!(listed(dir, "*/src/**/*.java"), ["x/src/q/V.java"]);
    assert_eq!(listed(dir, "?/*.java"), ["a/Y.java", "x/V.java"]);
    assert_eq!(listed(dir, "d/**/f/*.java"), ["d/e/f/W.java"]);
}

#[test]
fn paths_through_a_file_name_nothing() {
    let dir = tree();
    assert_eq!(listed(dir.path(), "a/c.txt/x"), [""; 0]);
    assert_eq!(listed(dir.path(), "a/c.txt/*.java"), [""; 0]);
}

#[cfg(windows)]
#[test]
fn backslashes_separate_segments_on_windows() {
    let dir = tree();
    assert_eq!(listed(dir.path(), r"a\*.java"), ["a/Y.java"]);
    assert_eq!(listed(dir.path(), r"a\**\*.java"), ["a/Y.java", "a/b/X.java"]);
}

#[test]
fn a_pattern_names_the_paths_it_lists_and_those_it_would() {
    let dir = tree();
    let dir = dir.path();
    let names = |text: &str, path: &str| {
        let pattern = FilePattern::try_from(text.to_owned()).expect("valid pattern");
        raddle_walk::Named::new(dir, &pattern)
            .expect("valid glob")
            .names(&dir.join(path))
    };
    for text in ["a", "a/c.txt", "a/*.java", "a/**/*.java", "**/*.java", "*/*/*/*.java"] {
        for file in ["a/b/X.java", "a/Y.java", "a/c.txt", ".raddle/Z.java", "d/e/f/W.java"] {
            assert_eq!(
                names(text, file),
                listed(dir, text).iter().any(|name| name == file),
                "{text} and {file}"
            );
        }
    }
    assert!(names("a/**/*.java", "a/gone/V.java"));
    assert!(!names("a", "ab/V.java"));
    assert!(names("./a/*.java", "a/Y.java"));
    assert!(names("d/../a/*.java", "d/../a/Y.java"));
}
