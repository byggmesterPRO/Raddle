use std::path::MAIN_SEPARATOR;

use raddle_model::{Projects, StartParameter, load};
use raddle_plan::Invocation;
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const COMPOSITE: &str = indoc! {r#"
    --- app/settings.toml
    name = "app"
    include = ["web"]
    include-build = ["../lib", { path = "../tools", name = "build-tools" }]
    --- app/build.toml
    [configurations.runtimeClasspath]
    [dependencies]
    runtimeClasspath = ["org.demo:core:1.0", { project = ":web" }]
    --- app/web/build.toml
    [configurations.default]
    [dependencies]
    default = ["org.demo:util:2.0"]
    --- lib/settings.toml
    name = "library"
    include = ["core", "util"]
    --- lib/core/build.toml
    group = "org.demo"
    [configurations.default]
    [dependencies]
    default = [{ project = ":util" }]
    --- lib/util/build.toml
    group = "org.demo"
    [configurations.default]
    --- tools/build.toml
"#};

#[test]
fn included_build_projects_substitute_modules_in_reports_like_gradle() {
    let dir = unpack(COMPOSITE).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir exists");
    let (build, _) = load(&dir.path().join("app"), StartParameter::default()).expect("build loads");
    let configuration = Some("runtimeClasspath");
    let invocations = [
        Invocation::Projects,
        Invocation::Dependencies { configuration },
        Invocation::DependencyInsight {
            configuration,
            dependency: Some("org.demo"),
            single_path: false,
            all_variants: false,
        },
    ];
    let out = invocations
        .iter()
        .map(|invocation| raddle_help::render(&build, Projects::ROOT, invocation))
        .collect::<String>();
    assert_fixture_snapshot!(
        COMPOSITE,
        out.replace(&*root.to_string_lossy(), "<dir>")
            .replace(MAIN_SEPARATOR, "/")
    );
}

const NOT_UNIQUE: &str = indoc! {r#"
    --- app/settings.toml
    name = "app"
    include-build = ["../a", "../b"]
    --- app/build.toml
    [configurations.runtimeClasspath]
    [dependencies]
    runtimeClasspath = ["org.demo:lib:1.0"]
    --- a/settings.toml
    name = "lib"
    --- a/build.toml
    group = "org.demo"
    [configurations.default]
    --- b/settings.toml
    name = "lib"
    --- b/build.toml
    group = "org.demo"
    [configurations.default]
"#};

#[test]
fn modules_offered_by_several_included_projects_fail_like_gradle() {
    let dir = unpack(NOT_UNIQUE).expect("fixture unpacks");
    let (build, _) = load(&dir.path().join("app"), StartParameter::default()).expect("build loads");
    let report = raddle_help::render(
        &build,
        Projects::ROOT,
        &Invocation::Dependencies {
            configuration: Some("runtimeClasspath"),
        },
    );
    let configurations = build.configurations();
    let failures = configurations
        .of(Projects::ROOT)
        .filter_map(|id| raddle_deps::files(&build, id).err())
        .map(|error| error.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_fixture_snapshot!(NOT_UNIQUE, format!("{report}\n{failures}"));
}
