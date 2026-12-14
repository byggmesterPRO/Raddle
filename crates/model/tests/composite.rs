use std::path::MAIN_SEPARATOR;

use raddle_model::{Relation, StartParameter, included_builds, load, project_property};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};
use strum::IntoEnumIterator;

fn render(fixture: &str) -> String {
    let dir = unpack(fixture).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir exists");
    let out = match load(&dir.path().join("app"), StartParameter::default()) {
        Err(error) => format!("error: {error}"),
        Ok((build, current)) => {
            let projects = build.projects();
            let builds = included_builds(projects).map(|root| format!("included: {}\n", projects.path(root)));
            let listed = projects.ids().map(|id| {
                let group = project_property(&build, id, "group");
                let root = project_property(&build, id, "rootProject");
                let name = projects.name(id);
                format!("{} ({}) name={name} group={group} root={root}\n", projects.path(id), projects.display(id))
            });
            let tasks = build.tasks().ids().map(|task| {
                let related = Relation::iter().flat_map(|relation| {
                    build
                        .tasks()
                        .related(task, relation)
                        .iter()
                        .map(move |&other| format!(" {relation:?}={}", build.tasks().path(other)))
                });
                format!("{}{}\n", build.tasks().path(task), related.collect::<String>())
            });
            format!("current: {}\n", projects.path(current)) + &builds.chain(listed).chain(tasks).collect::<String>()
        }
    };
    out.replace(&*root.to_string_lossy(), "<dir>").replace(MAIN_SEPARATOR, "/")
}

const COMPOSITE: &str = indoc! {r#"
    --- app/settings.toml
    name = "app"
    include = ["web"]
    include-build = ["../lib", { path = "../tools", name = "build-tools" }, "../lib"]
    --- app/build.toml
    [configurations.runtimeClasspath]
    [dependencies]
    runtimeClasspath = ["org.demo:core:1.0", "org.other:missing:1.0"]
    [tasks.dist]
    type = "Copy"
    from = [{ configuration = "runtimeClasspath" }]
    into = "build/dist"
    --- app/web/build.toml
    --- lib/settings.toml
    name = "library"
    include = ["core"]
    --- lib/build.toml
    [tasks.check]
    depends-on = [":core:check", "core:jar"]
    --- lib/core/build.toml
    group = "org.demo"
    [configurations.default]
    artifacts = ["jar"]
    [tasks.jar]
    [tasks.check]
    --- tools/build.toml
    [tasks.lint]
    depends-on = [":format"]
    [tasks.format]
"#};

#[test]
fn included_builds_join_the_build_tree_like_gradle() {
    assert_fixture_snapshot!(COMPOSITE, render(COMPOSITE));
}

#[test]
fn included_build_errors_match_gradle() {
    let fixtures = [
        indoc! {r#"
            --- app/settings.toml
            include-build = ["../missing"]
        "#},
        indoc! {r#"
            --- app/settings.toml
            include-build = ["../file"]
            --- file
        "#},
        indoc! {r#"
            --- app/settings.toml
            include-build = ["../one/lib", "../two/lib"]
            --- one/lib/build.toml
            --- two/lib/build.toml
        "#},
        indoc! {r#"
            --- app/settings.toml
            include = ["lib"]
            include-build = ["../lib"]
            --- app/lib/build.toml
            --- lib/build.toml
        "#},
        indoc! {r#"
            --- app/settings.toml
            include-build = [{ path = "../lib", name = "buildSrc" }]
            --- lib/build.toml
        "#},
        indoc! {r#"
            --- app/settings.toml
            include-build = ["../lib"]
            --- lib/build.toml
            [tasks.check]
            depends-on = [":missing:check"]
        "#},
    ];
    let out = fixtures.map(render).join("\n");
    assert_fixture_snapshot!(&fixtures.join("\n"), out);
}
