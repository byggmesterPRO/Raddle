use std::{borrow::Cow, error::Error, fmt::Write, fs, iter, num::NonZeroUsize, path::Path};

use raddle_exec::{Options, execute};
use raddle_model::{Build, PluginError, Projects, StartParameter, load};
use raddle_plan::{Invocation, plan};
use raddle_testing::{assert_fixture_snapshot, indoc, quietly, unpack};
use walkdir::WalkDir;
use zip::ZipArchive;

const NOTHING: &[&str] = &[];

const MARKER: &str =
    "org/example/greeting/org.example.greeting.gradle.plugin/1.0/org.example.greeting.gradle.plugin-1.0.pom";

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

const PLUGIN: &str = indoc! {r#"
    --- settings.toml
    name = "greeting"
    --- gradle.properties
    group=org.example
    version=1.0
    --- build.toml
    plugins = ["java-gradle-plugin", "maven-publish"]
    [publishing]
    repositories = [{ maven = { name = "internal", url = "build/repo" } }]
    [gradle-plugin.plugins.greeting]
    id = "org.example.greeting"
    implementation-class = "org.example.GreetingPlugin"
    display-name = "Greeting plugin"
    description = "Says hello & waves"
    [gradle-plugin.plugins.farewell]
    implementation-class = "org.example.FarewellPlugin"
    --- src/main/resources/greeting.txt
    hello
    --- consumer/settings.toml
    name = "consumer"
    [plugin-management]
    repositories = [{ maven = "../build/repo" }]
    --- consumer/build.toml
    plugins = [{ id = "org.example.greeting", version = "1.0", apply = false }]
"#};

fn run(dir: &Path, requested: &[&str]) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, requested, NOTHING).expect("plan builds");
    let summary =
        quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
    summary.into_failures().iter().fold(String::new(), |mut out, failure| {
        let mut causes = iter::successors(failure.source(), |&cause| cause.source());
        let written = write!(out, "{failure}").and_then(|()| causes.try_for_each(|cause| write!(out, "\n> {cause}")));
        written.map_or_else(|_| String::new(), |()| out)
    })
}

fn listing(root: &Path) -> String {
    WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let relative = entry.path().strip_prefix(root).unwrap_or_else(|_| entry.path());
            relative.to_string_lossy().replace('\\', "/")
        })
        .filter(|name| !name.contains("maven-metadata"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("generated file is readable")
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

fn rejected(dir: &Path, build: &str) -> String {
    fs::write(dir.join("build.toml"), build).expect("build file writes");
    load(dir, StartParameter::default()).map_or_else(|error| format!("{error}\n"), |_| "loaded\n".to_owned())
}

#[test]
fn plugins_are_described_published_and_resolved_like_gradle() {
    let dir = unpack(PLUGIN).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir exists");
    let (build, _) = load(&root, StartParameter::default()).expect("build loads");
    let tasks = raddle_help::render(&build, Projects::ROOT, &Invocation::Tasks { all: false });
    let failures = run(&root, &["publish", "pluginUnderTestMetadata"]);
    let descriptors = root.join("build/pluginDescriptors");
    let jar = ZipArchive::new(fs::File::open(root.join("build/libs/greeting-1.0.jar")).expect("jar opens"))
        .and_then(|zip| {
            zip.file_names()
                .map(|name| name.map(Cow::into_owned))
                .collect::<Result<Vec<_>, _>>()
        })
        .expect("jar reads");
    let escaped = root.to_string_lossy().replace('\\', "/").replace(':', "\\:");
    let metadata = read(&root.join("build/pluginUnderTestMetadata/plugin-under-test-metadata.properties"))
        .replace(&escaped, "<dir>")
        .replace("\\:", ";");
    let marker = read(&root.join("build/repo").join(MARKER));
    let consumer = root.join("consumer");
    let (consuming, _) = load(&consumer, StartParameter::default()).expect("consumer loads");
    let resolved =
        raddle_script::apply(&consuming).map_or_else(|error| format!("error: {error}"), |()| classpath(&consuming));
    let errors = [
        "plugins = [\"java-gradle-plugin\"]\n[gradle-plugin.plugins.greeting]\nid = \"org.example.greeting\"\n",
        "plugins = [\"java\"]\n[gradle-plugin]\nautomated-publishing = false\n",
        "plugins = [\"java-gradle-plugin\", \"maven-publish\"]\n[gradle-plugin]\nautomated-publishing = false\n",
    ]
    .map(|text| rejected(&root, text))
    .concat();
    let unpublished = load(&root, StartParameter::default())
        .map_or_else(
            |_| String::new(),
            |(build, _)| raddle_help::render(&build, Projects::ROOT, &Invocation::Tasks { all: true }),
        )
        .lines()
        .filter(|line| line.contains("Publication"))
        .count();
    let published = listing(&root.join("build/repo"));
    let described = ["org.example.greeting", "farewell"].map(|id| read(&descriptors.join(format!("{id}.properties"))));
    let sections = [
        tasks,
        format!("failures: {failures}"),
        published,
        described.concat(),
        format!("jar: {jar:?}"),
        format!("metadata: {metadata}"),
        marker,
        format!("consumer: {resolved}"),
        errors,
        format!("publication tasks without automated publishing: {unpublished}"),
    ];
    assert_fixture_snapshot!(PLUGIN, sections.join("\n"));
}
