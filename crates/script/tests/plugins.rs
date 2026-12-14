use std::{error::Error, iter, path::MAIN_SEPARATOR};

use raddle_model::{Build, PluginError, Projects, StartParameter, load};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const REPOSITORIES: &str = indoc! {r"
    --- plugins/org/example/greeting/org.example.greeting.gradle.plugin/1.0/org.example.greeting.gradle.plugin-1.0.pom
    <project>
      <groupId>org.example.greeting</groupId><artifactId>org.example.greeting.gradle.plugin</artifactId><version>1.0</version>
      <packaging>pom</packaging>
      <dependencies><dependency><groupId>org.example</groupId><artifactId>greeting</artifactId><version>1.0</version></dependency></dependencies>
    </project>
    --- plugins/org/example/greeting/1.0/greeting-1.0.pom
    <project>
      <groupId>org.example</groupId><artifactId>greeting</artifactId><version>1.0</version>
    </project>
    --- plugins/org/example/greeting/1.0/greeting-1.0.jar
    greeting
    --- tools/org/example/tool/2.0/tool-2.0.pom
    <project>
      <groupId>org.example</groupId><artifactId>tool</artifactId><version>2.0</version>
    </project>
    --- tools/org/example/tool/2.0/tool-2.0.jar
    tool
"};

fn render((settings, build): (&str, &str)) -> String {
    let fixture = format!("--- settings.toml\nname = \"demo\"\n{settings}{REPOSITORIES}--- build.toml\n{build}");
    let dir = unpack(&fixture).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir exists");
    let outcome = match load(dir.path(), StartParameter::default()) {
        Err(error) => format!("error: {error}"),
        Ok((build, _)) => match raddle_script::apply(&build) {
            Ok(()) => classpath(&build),
            Err(error) => iter::successors(error.source(), |&cause| cause.source())
                .fold(format!("error: {error}"), |message, cause| {
                    format!("{message}\n> {cause}")
                }),
        },
    };
    let root = root.to_string_lossy().replace(MAIN_SEPARATOR, "/");
    format!("{settings}{build}=> {outcome}\n\n")
        .replace(MAIN_SEPARATOR, "/")
        .replace(&root, "<dir>")
        .replace("file:/<dir>", "file:<dir>")
}

fn classpath(build: &Build) -> String {
    let mut out = String::from("classpath []");
    let listed = build.configurations().buildscript(
        Projects::ROOT,
        (
            |_| true,
            |classpath| {
                out = raddle_deps::files(build, classpath).map_or_else(
                    |error| format!("error: {error}"),
                    |files| {
                        let names = files.iter().filter_map(|file| match file {
                            raddle_deps::File::Path(path) => {
                                path.file_name().map(|name| name.to_string_lossy().into_owned())
                            }
                            raddle_deps::File::Pattern(..) => None,
                        });
                        format!("classpath {:?}", names.collect::<Vec<_>>())
                    },
                );
                Ok::<(), PluginError>(())
            },
        ),
    );
    listed.map_or_else(|error| format!("error: {error}"), |()| out)
}

const REPOSITORY: &str = "[plugin-management]\nrepositories = [{ maven = \"plugins\" }]\n";

#[test]
fn plugin_requests_resolve_through_plugin_repositories_like_gradle() {
    let out = [
        (
            REPOSITORY,
            indoc! {r#"
                plugins = ["java", { id = "org.example.greeting", version = "1.0", apply = false }]
                [buildscript]
                repositories = [{ maven = "tools" }]
                [buildscript.dependencies]
                classpath = ["org.example:tool:2.0"]
            "#},
        ),
        (
            REPOSITORY,
            "plugins = [{ id = \"org.example.greeting\", version = \"1.0\" }]\n",
        ),
        (
            "[plugin-management]\nrepositories = [{ maven = \"plugins\" }, { maven = \"mirror\" }]\n",
            "plugins = [{ id = \"org.example.missing\", version = \"2.0\" }]\n",
        ),
        (
            indoc! {r#"
                [plugin-management]
                repositories = [{ maven = "plugins" }]
                plugins = [{ id = "org.example.greeting", version = "1.0" }]
            "#},
            "plugins = [{ id = \"org.example.greeting\", apply = false }]\n",
        ),
        (
            indoc! {r#"
                [plugin-management]
                repositories = [{ maven = "plugins" }]
                [[plugin-management.resolution-strategy.each-plugin]]
                id = "org.example.renamed"
                use-module = "org.example:greeting:1.0"
            "#},
            "plugins = [{ id = \"org.example.renamed\", apply = false }]\n",
        ),
        (
            indoc! {r#"
                [plugin-management]
                repositories = [{ maven = "plugins" }]
                [[plugin-management.resolution-strategy.each-plugin]]
                id = "org.example.greeting"
                use-version = "3.0"
            "#},
            "plugins = [{ id = \"org.example.greeting\", version = \"1.0\", apply = false }]\n",
        ),
        (
            "",
            indoc! {r#"
                [buildscript]
                repositories = [{ maven = "tools" }]
                [buildscript.dependencies]
                classpath = ["org.example:absent:1.0"]
            "#},
        ),
    ]
    .map(render)
    .concat();
    assert_fixture_snapshot!(REPOSITORIES, out);
}

#[test]
fn plugin_requests_fail_like_gradle() {
    let out = [
        ("", "plugins = [\"org.example.unknown\"]\n"),
        ("", "plugins = [\"unknown\"]\n"),
        ("", "plugins = [\"org.gradle.java\"]\n"),
        ("", "plugins = [{ id = \"java\", version = \"1.0\" }]\n"),
        ("", "plugins = [{ id = \"java\", apply = false }]\n"),
        (
            "[[plugin-management.resolution-strategy.each-plugin]]\nid = \"java\"\nuse-module = \"org.example:java:1.0\"\n",
            "plugins = [\"java\"]\n",
        ),
        ("", "plugins = [\"base\",\n  { id = \"base\" }]\n"),
        ("", "plugins = [{ id = \"\" }]\n"),
        ("", "plugins = [{ id = \"org.example.empty\", version = \"\" }]\n"),
        (
            "[plugin-management]\nplugins = [{ id = \"org.example.x\", version = \"1.0\", apply = true }]\n",
            "",
        ),
        (
            "[plugin-management]\nplugins = [{ id = \"org.example.x\", version = \"1.0\" }, { id = \"org.example.x\", version = \"2.0\" }]\n",
            "",
        ),
        (
            "[[plugin-management.resolution-strategy.each-plugin]]\nid = \"org.example.x\"\nuse-module = \"org.example:x\"\n",
            "plugins = [{ id = \"org.example.x\", version = \"1.0\" }]\n",
        ),
        ("", "plugins = [\"org..x\"]\n"),
        ("", "plugins = [\"bad id\"]\n"),
    ]
    .map(render)
    .concat();
    assert_fixture_snapshot!(REPOSITORIES, out);
}

#[test]
fn plugins_on_a_parent_classpath_are_found_like_gradle() {
    let settings = "include = [\"app\"]\n[plugin-management]\nrepositories = [{ maven = \"plugins\" }]\n";
    let root = "plugins = [{ id = \"org.example.greeting\", version = \"1.0\", apply = false }]\n--- app/build.toml\n";
    let out = [
        "plugins = [{ id = \"org.example.greeting\", apply = false }]\n",
        "plugins = [{ id = \"org.example.greeting\", version = \"1.0\", apply = false }]\n",
        "plugins = [{ id = \"org.example.greeting\", version = \"2.0\", apply = false }]\n",
        "plugins = [\"org.example.greeting\"]\n",
    ]
    .map(|app| render((settings, &format!("{root}{app}"))))
    .concat();
    assert_fixture_snapshot!(REPOSITORIES, out);
}
