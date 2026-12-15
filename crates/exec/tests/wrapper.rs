use std::{error::Error, fmt::Write, fs, iter, num::NonZeroUsize, path::Path};

use raddle_exec::{Options, execute};
use raddle_model::{Projects, StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{assert_fixture_snapshot, indoc, quietly, unpack};

const NOTHING: &[&str] = &[];

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

const FILES: [&str; 3] = ["gradle/wrapper/gradle-wrapper.properties", "gradlew", "gradlew.bat"];

fn causes(error: &impl Error) -> String {
    iter::successors(error.source(), |&cause| cause.source())
        .fold(error.to_string(), |out, cause| format!("{out}\n> {cause}"))
}

fn run(dir: &Path, requested: &[&str]) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let mut out = format!("$ {}\n", requested.join(" "));
    match plan(&build, current, requested, NOTHING) {
        Err(error) => writeln!(out, "{}", causes(&error)).expect("strings are writable"),
        Ok(plan) => {
            let summary =
                quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
            summary
                .into_failures()
                .iter()
                .for_each(|failure| writeln!(out, "{}", causes(failure)).expect("strings are writable"));
        }
    }
    FILES.iter().for_each(|file| {
        let written = match *file {
            "gradlew" | "gradlew.bat" => fs::metadata(dir.join(file)).map(|meta| format!("{} bytes\n", meta.len())),
            _ => fs::read_to_string(dir.join(file)),
        };
        let text = written.unwrap_or_else(|_| "missing\n".to_owned());
        write!(out, "--- {file}\n{text}").expect("strings are writable");
    });
    out
}

const WRAPPED: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    --- build.toml
    --- gradle/wrapper/gradle-wrapper.jar
    jar
    --- gradle/wrapper/gradle-wrapper.properties
    distributionBase=project
    distributionSha256Sum=abc
    distributionUrl=https\://services.gradle.org/distributions/gradle-8.14-all.zip
    networkTimeout=5000
"#};

#[test]
fn wrapper_writes_properties_and_scripts_like_gradle() {
    let dir = unpack(WRAPPED).expect("fixture unpacks");
    let requests: [&[&str]; 7] = [
        &["wrapper"],
        &["wrapper", "--gradle-version", "8.14.3", "--no-validate-url"],
        &[
            "wrapper",
            "--gradle-version",
            "8.14.3",
            "--validate-url",
            "--no-validate-url",
            "--distribution-type",
            "BIN",
            "--gradle-distribution-sha256-sum",
            "d3f",
            "--retries",
            "3",
        ],
        &[
            "wrapper",
            "--gradle-distribution-url",
            "file:///nowhere/gradle-1-bin.zip",
            "--validate-url",
        ],
        &["wrapper", "--gradle-version", "nine"],
        &["wrapper", "--distribution-type", "zip"],
        &["wrapper", "--network-timeout", "soon"],
    ];
    let out = requests.map(|requested| run(dir.path(), requested)).concat();
    assert_fixture_snapshot!(WRAPPED, out);
}

const FRESH: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    include = ["lib"]
    --- build.toml
    --- lib/build.toml
"#};

#[test]
fn wrapper_without_a_wrapper_jar_fails_like_gradle() {
    let dir = unpack(FRESH).expect("fixture unpacks");
    let out = [&["wrapper"][..], &["lib:wrapper"]]
        .map(|requested| run(dir.path(), requested))
        .concat();
    assert_fixture_snapshot!(FRESH, out);
}

#[test]
fn wrapper_help_lists_its_options_like_gradle() {
    let dir = unpack(FRESH).expect("fixture unpacks");
    let (build, current) = load(dir.path(), StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, &["help", "--task", "wrapper"], NOTHING).expect("plan builds");
    let out = plan
        .nodes()
        .find_map(|node| plan.invocation(node))
        .map_or_else(String::new, |invocation| {
            raddle_help::render(&build, Projects::ROOT, invocation)
        });
    assert_fixture_snapshot!(FRESH, out);
}
