use std::{
    collections::BTreeMap,
    env::consts::EXE_EXTENSION,
    ffi::OsString,
    fs, iter,
    path::{Path, PathBuf},
};

use raddle_testing::{assert_fixture_snapshot, indoc, unpack};
use raddle_toolchain::{Environment, JavaTool, Registry, Spec};

struct Machine {
    gradle: PathBuf,
    home: PathBuf,
    properties: Vec<(&'static str, String)>,
    variables: Vec<(&'static str, String)>,
}

impl Environment for Machine {
    fn property(&self, name: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    fn gradle_user_home(&self) -> Option<&Path> {
        Some(&self.gradle)
    }

    fn variable(&self, name: &str) -> Option<OsString> {
        self.variables
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }

    fn user_home(&self) -> Option<PathBuf> {
        Some(self.home.to_path_buf())
    }
}

const SPECS: &str = indoc! {r#"
    default = {}
    seventeen = { language-version = 17 }
    temurin = { language-version = 17, vendor = "adoptium" }
    oracle = { language-version = 17, vendor = "oracle" }
    azul = { language-version = 17, vendor = { matching = "AZUL" } }
    j9 = { language-version = 17, implementation = "j9" }
    native = { language-version = 17, native-image-capable = true }
    eleven = { language-version = 11 }
    legacy = { language-version = 4 }
    invalid = { vendor = "amazon" }
"#};

const INSTALLATIONS: &str = indoc! {r#"
    --- jdks/temurin-17/release
    JAVA_VERSION="17.0.2"
    IMPLEMENTOR="Eclipse Adoptium"
    --- jdks/temurin-17/bin/java
    --- jdks/temurin-17/bin/javac
    --- jdks/temurin-17/bin/javadoc
    --- jdks/temurin-17/bin/jar
    --- jdks/zulu-17/release
    JAVA_VERSION="17.0.9"
    IMPLEMENTOR="Azul Systems, Inc."
    --- jdks/zulu-17/bin/java
    --- jdks/zulu-17/bin/javac
    --- jdks/zulu-17/bin/javadoc
    --- jdks/zulu-17/bin/jar
    --- jdks/semeru-17/release
    JAVA_VERSION="17.0.1"
    IMPLEMENTOR="IBM Corporation"
    JVM_VARIANT="Openj9"
    --- jdks/semeru-17/bin/java
    --- jdks/graal-17/release
    JAVA_VERSION="17.0.8"
    IMPLEMENTOR="GraalVM Community"
    --- jdks/graal-17/bin/java
    --- jdks/graal-17/bin/javac
    --- jdks/graal-17/bin/native-image
    --- jdks/temurin-11/jre/release
    JAVA_VERSION="11.0.20"
    IMPLEMENTOR="Eclipse Adoptium"
    --- jdks/temurin-11/jre/bin/java
    --- jdks/missing-release/bin/java
    --- jdks/no-java/release
    JAVA_VERSION="17.0.3"
"#};

const DETECTED: &str = indoc! {r#"
    --- gradle/jdks/provisioned-41/.ready
    --- gradle/jdks/provisioned-41/release
    JAVA_VERSION="41"
    --- gradle/jdks/provisioned-41/bin/java
    --- gradle/jdks/unready-41/release
    JAVA_VERSION="41.0.1"
    --- gradle/jdks/unready-41/bin/java
    --- env/fromenv-42/release
    JAVA_VERSION="42"
    --- env/fromenv-42/bin/java
    --- home/.sdkman/candidates/java/sdkman-43/release
    JAVA_VERSION="43"
    --- home/.sdkman/candidates/java/sdkman-43/bin/java
    --- home/.asdf/installs/java/asdf-44/release
    JAVA_VERSION="44"
    --- home/.asdf/installs/java/asdf-44/bin/java
    --- idea/intellij-45/release
    JAVA_VERSION="45"
    --- idea/intellij-45/bin/java
    --- jabba/jdk/jabba-46/release
    JAVA_VERSION="46"
    --- jabba/jdk/jabba-46/bin/java
"#};

const DETECTED_SPECS: &str = indoc! {r#"
    provisioned = { language-version = 41 }
    from-env = { language-version = 42 }
    sdkman = { language-version = 43 }
    asdf = { language-version = 44 }
    intellij = { language-version = 45 }
    jabba = { language-version = 46 }
    unmatched = { language-version = 47 }
"#};

fn executables(root: &Path) {
    let bins = walk(root).filter(|dir| dir.ends_with("bin"));
    bins.flat_map(|bin| fs::read_dir(bin).expect("bin lists").flatten())
        .map(|entry| entry.path())
        .for_each(|tool| fs::rename(&tool, tool.with_extension(EXE_EXTENSION)).expect("tool renames"));
}

fn walk(root: &Path) -> impl Iterator<Item = PathBuf> {
    let mut pending = vec![root.to_path_buf()];
    iter::from_fn(move || {
        let dir = pending.pop()?;
        pending.extend(
            fs::read_dir(&dir)
                .expect("dir lists")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir()),
        );
        Some(dir)
    })
}

fn render(root: &Path, machine: &Machine, specs: &str, tools: &[JavaTool]) -> String {
    let specs: BTreeMap<String, Spec> = toml::from_str(specs).expect("specs parse");
    let registry = Registry::discover(machine, specs.values());
    let root = root.to_string_lossy();
    specs
        .iter()
        .flat_map(|(name, spec)| tools.iter().map(move |&tool| (name, spec, tool)))
        .map(|(name, spec, tool)| {
            let found = registry.find(spec, tool).map_or_else(
                |unavailable| {
                    let message = unavailable.to_string();
                    let os = message
                        .split_once("machine (")
                        .and_then(|(_, rest)| rest.split_once(')'))
                        .map_or("", |(os, _)| os);
                    message.replace(&format!("({os})"), "(<os>)")
                },
                |toolchain| toolchain.tool(tool).with_extension("").to_string_lossy().into_owned(),
            );
            let found = found.replace(&*root, "<root>").replace('\\', "/");
            format!("{name} {}: {found}\n", <&str>::from(tool))
        })
        .collect()
}

fn listed(root: &Path, dirs: &[&str]) -> String {
    dirs.iter()
        .map(|dir| root.join(dir).to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn toolchains_match_and_order_like_gradle() {
    let dir = unpack(INSTALLATIONS).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir resolves");
    executables(&root);
    let paths = listed(
        &root,
        &[
            "jdks/temurin-17",
            "jdks/zulu-17",
            "jdks/semeru-17",
            "jdks/graal-17",
            "jdks/temurin-11",
            "jdks/missing-release",
            "jdks/no-java",
            "jdks/absent",
        ],
    );
    let machine = Machine {
        gradle: root.join("gradle"),
        home: root.join("home"),
        properties: vec![
            ("org.gradle.java.installations.paths", paths),
            ("org.gradle.java.installations.auto-detect", "false".to_owned()),
        ],
        variables: vec![("JAVA_HOME", root.join("jdks/temurin-11/jre").to_string_lossy().into_owned())],
    };
    let out = render(&root, &machine, SPECS, &[JavaTool::Javac, JavaTool::Java]);
    assert_fixture_snapshot!(INSTALLATIONS, out);
}

#[test]
fn toolchains_are_detected_from_gradle_locations() {
    let dir = unpack(DETECTED).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir resolves");
    executables(&root);
    let machine = Machine {
        gradle: root.join("gradle"),
        home: root.join("home"),
        properties: vec![
            ("org.gradle.java.installations.fromEnv", " FROM_ENV ,UNSET".to_owned()),
            (
                "org.gradle.java.installations.idea-jdks-directory",
                root.join("idea").to_string_lossy().into_owned(),
            ),
            ("org.gradle.java.installations.auto-download", "FALSE".to_owned()),
        ],
        variables: vec![
            ("FROM_ENV", root.join("env/fromenv-42").to_string_lossy().into_owned()),
            ("JABBA_HOME", root.join("jabba").to_string_lossy().into_owned()),
        ],
    };
    let out = render(&root, &machine, DETECTED_SPECS, &[JavaTool::Java]);
    assert_fixture_snapshot!(DETECTED, out);
}
