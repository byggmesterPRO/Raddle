use std::{env::consts::EXE_EXTENSION, fs, iter, path::Path};

use raddle_model::{JavaTool, Projects, StartParameter, load};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const TASKS: [&str; 4] = [":compileJava", ":compileTestJava", ":javadoc", ":run"];

fn render(fixture: &str, jdks: &[&str]) -> String {
    let dir = unpack(fixture).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir resolves");
    jdks.iter()
        .flat_map(|jdk| fs::read_dir(root.join(jdk).join("bin")).expect("bin lists").flatten())
        .map(|entry| entry.path())
        .for_each(|tool| fs::rename(&tool, tool.with_extension(EXE_EXTENSION)).expect("tool renames"));
    let paths = jdks
        .iter()
        .map(|jdk| root.join(jdk).to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(",");
    let system = vec![
        ("org.gradle.java.installations.paths".to_owned(), paths),
        ("org.gradle.java.installations.auto-detect".to_owned(), "false".to_owned()),
    ];
    let home = root.join("home");
    let start = StartParameter::new(Some(&home), iter::empty(), system, Vec::new());
    let out = match load(&root, start) {
        Ok((build, _)) => {
            let tasks = build.tasks();
            let toolchains = tasks
                .ids()
                .filter(|&task| TASKS.contains(&tasks.path(task).as_ref()))
                .map(|task| {
                    let found = build.toolchain(task).map_or_else(
                        |unavailable| normalized_os(&unavailable.to_string()),
                        |toolchain| toolchain.tool(JavaTool::Java).with_extension("").display().to_string(),
                    );
                    format!("{}: {found}\n", tasks.path(task))
                });
            let jvm = build
                .configurations()
                .of(Projects::ROOT)
                .find(|&id| build.configurations().get(id).name() == "compileClasspath")
                .and_then(|id| build.target_jvm(id));
            toolchains.chain(iter::once(format!("compileClasspath jvm: {jvm:?}\n"))).collect()
        }
        Err(error) => format!("error: {error}"),
    };
    out.replace(&*root.to_string_lossy(), "<root>").replace('\\', "/")
}

fn normalized_os(message: &str) -> String {
    let os = message
        .split_once("machine (")
        .and_then(|(_, rest)| rest.split_once(')'))
        .map_or("", |(os, _)| os);
    message.replace(&format!("({os})"), "(<os>)")
}

#[test]
fn tasks_use_the_project_toolchain_unless_they_name_their_own() {
    let fixture = indoc! {r#"
        --- settings.toml
        name = "app"
        --- build.toml
        plugins = ["application"]
        [java]
        toolchain = { language-version = 29 }
        [application]
        main-class = "app.Main"
        [tasks.javadoc]
        javadoc-tool = { language-version = 30, vendor = "amazon" }
        [tasks.run]
        java-launcher = { language-version = 31 }
        --- jdks/jdk-29/release
        JAVA_VERSION="29.0.1"
        --- jdks/jdk-29/bin/java
        --- jdks/jdk-29/bin/javac
        --- jdks/jdk-30/release
        JAVA_VERSION="30"
        IMPLEMENTOR="Amazon.com Inc."
        --- jdks/jdk-30/bin/java
        --- jdks/jdk-30/bin/javadoc
    "#};
    let out = render(fixture, &["jdks/jdk-29", "jdks/jdk-30"]);
    assert_fixture_snapshot!(fixture, out);
}

#[test]
fn toolchain_language_versions_must_be_positive_like_gradle() {
    let fixture = indoc! {r#"
        --- build.toml
        plugins = ["java"]
        [java]
        toolchain = { language-version = 0 }
    "#};
    assert_fixture_snapshot!(fixture, render(fixture, &[]));
}

#[test]
fn toolchain_properties_belong_to_their_task_types() {
    let fixture = indoc! {r#"
        --- build.toml
        plugins = ["java"]
        [tasks.jar]
        java-compiler = { language-version = 17 }
    "#};
    assert_fixture_snapshot!(fixture, render(fixture, &[]));
}
