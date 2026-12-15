use std::{
    error::Error,
    fmt::{self, Write},
    path::MAIN_SEPARATOR,
};

use raddle_testing::{assert_fixture_snapshot, indoc, unpack};
use raddle_tooling::{Connection, Connector, GradleBuild, GradleProject, Model};

const MODELS: &str = indoc! {r#"
    --- demo/settings.toml
    name = "demo"
    include = ["app", "lib"]
    include-build = ["../tools"]
    --- demo/gradle.properties
    org.gradle.jvmargs=-Xmx1g -Dfile.encoding=UTF-8
    org.gradle.java.home=/opt/jdk
    --- demo/build.toml
    description = "The demo build."
    --- demo/app/build.toml
    description = "The app."
    [tasks.copy]
    type = "Copy"
    description = "Copies the sources."
    group = "build"
    from = ["src"]
    into = "out"
    --- demo/lib/build.toml
    --- tools/settings.toml
    name = "tools"
    include = ["plugin"]
    --- tools/build.toml
    --- tools/plugin/build.toml
    --- home/gradle.properties
"#};

const COPY: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    --- src/a.txt
    a
    --- build.toml
    [tasks.copy]
    type = "Copy"
    from = ["src"]
    into = "out"
    [tasks.empty]
    type = "Copy"
    from = ["missing"]
    into = "none"
    [tasks.assemble]
    depends-on = ["copy", "empty"]
"#};

const REQUESTS: [&str; 4] = [
    "GradleProject",
    "org.gradle.tooling.model.gradle.GradleBuild",
    "org.gradle.tooling.model.build.BuildEnvironment",
    "org.gradle.tooling.model.eclipse.EclipseProject",
];

fn render(out: &mut String, model: Model<'_>) -> fmt::Result {
    match model {
        Model::GradleProject(project) => {
            let found = project.find_by_path(":lib").map(|found| found.project().name);
            writeln!(out, "find ':lib': {found:?}")?;
            project_tree(out, project, "")
        }
        Model::GradleBuild(build) => gradle_build(out, build),
        Model::BuildEnvironment(environment) => {
            let (gradle, java) = (environment.gradle, environment.java);
            writeln!(
                out,
                "build environment of {}: raddle {}, user home {}, java home {}, jvm arguments [{}]",
                environment.build_identifier.root_dir.display(),
                gradle.gradle_version,
                gradle
                    .gradle_user_home
                    .map_or_else(String::new, |home| home.display().to_string()),
                java.java_home
                    .map_or_else(String::new, |home| home.display().to_string()),
                java.jvm_arguments.collect::<Vec<_>>().join(", ")
            )
        }
    }
}

fn project_tree(out: &mut String, project: GradleProject<'_>, indent: &str) -> fmt::Result {
    let basic = project.project();
    writeln!(
        out,
        "{indent}project {} at {} ({:?}) in {} building into {}, parent {:?}",
        basic.name,
        basic.project_identifier.project_path,
        project.description(),
        basic.project_directory.display(),
        project.build_directory(),
        project.parent().map(|parent| parent.project().name)
    )?;
    project.tasks().try_for_each(|task| {
        writeln!(
            out,
            "{indent}  task {} named {} in group {:?}, public {}, {:?}",
            task.path, task.name, task.group, task.public, task.description
        )
    })?;
    let nested = format!("{indent}    ");
    project
        .children()
        .try_for_each(|child| project_tree(out, child, &nested))
}

fn gradle_build(out: &mut String, build: GradleBuild<'_>) -> fmt::Result {
    writeln!(
        out,
        "build {} with root project {}",
        build.build_identifier().root_dir.display(),
        build.root_project().project().name
    )?;
    build.projects().try_for_each(|project| {
        let basic = project.project();
        writeln!(
            out,
            "  project {} at {} ({}) parent {:?} children {:?}",
            basic.name,
            basic.project_identifier.project_path,
            basic.build_tree_path,
            project.parent().map(|parent| parent.project().name),
            project.children().map(|child| child.project().name).collect::<Vec<_>>()
        )
    })?;
    build
        .included_builds()
        .try_for_each(|included| gradle_build(out, included))
}

fn launched(connection: &Connection, tasks: &[&str]) -> String {
    let (mut output, mut events) = (Vec::<u8>::new(), String::new());
    let result = connection
        .new_build()
        .for_tasks(tasks)
        .set_standard_output(&mut output)
        .add_progress_listener(&mut |event| writeln!(events, "{event}").unwrap_or(()))
        .run()
        .map_or_else(
            |error| {
                let cause = error.source().map_or_else(String::new, ToString::to_string);
                format!("{error}\n> {cause}")
            },
            |()| "build succeeded".to_owned(),
        );
    format!("{}{events}{result}\n", String::from_utf8_lossy(&output))
}

#[test]
fn models_describe_the_build_like_gradle() {
    let dir = unpack(MODELS).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir resolves");
    let home = root.join("home");
    let connection = Connector::for_project_directory(&root.join("demo"))
        .use_gradle_user_home_dir(&home)
        .connect()
        .expect("build connects");
    let mut out = String::new();
    REQUESTS
        .iter()
        .try_for_each(|name| match connection.model(name) {
            Ok(model) => render(&mut out, model),
            Err(error) => writeln!(out, "{error}"),
        })
        .expect("models render");
    assert_fixture_snapshot!(
        MODELS,
        out.replace(&*root.to_string_lossy(), "<dir>")
            .replace(MAIN_SEPARATOR, "/")
            .replace(env!("CARGO_PKG_VERSION"), "<version>")
    );
}

#[test]
fn build_launcher_runs_tasks_and_reports_progress_like_gradle() {
    let dir = unpack(COPY).expect("fixture unpacks");
    let home = unpack("--- gradle.properties\n").expect("user home unpacks");
    let connection = Connector::for_project_directory(dir.path())
        .use_gradle_user_home_dir(home.path())
        .connect()
        .expect("build connects");
    let out = [
        launched(&connection, &["assemble"]),
        launched(&connection, &["assemble"]),
        launched(&connection, &["zzz"]),
    ];
    assert_fixture_snapshot!(COPY, out.join("---\n").replace(env!("CARGO_PKG_VERSION"), "<version>"));
}
