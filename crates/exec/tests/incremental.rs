use std::{fmt::Write, fs, num::NonZeroUsize, path::Path};

use raddle_exec::{Options, execute};
use raddle_model::{StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{assert_fixture_snapshot, indoc, quietly, unpack};

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};
const REQUESTED: [&str; 1] = [":compileJava"];
const EXCLUDED: [&str; 0] = [];

const ARGUMENTS: &str = "build/tmp/compileJava/java-compiler-args.txt";
const SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

fn summary(dir: &Path) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, &REQUESTED, &EXCLUDED).expect("plan builds");
    let summary =
        quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
    let statistics = summary.to_string();
    summary.into_failures().iter().fold(statistics, |mut out, failure| {
        write!(out, "\n{failure}").map_or_else(|_| String::new(), |()| out)
    })
}

fn compiled(dir: &Path) -> String {
    let Ok(arguments) = fs::read_to_string(dir.join(ARGUMENTS)) else {
        return "not compiled".to_owned();
    };
    fs::remove_file(dir.join(ARGUMENTS)).expect("arguments are removable");
    let arguments = arguments.replace("\\\\", "/").replace('\\', "/");
    let mut lines = arguments.lines();
    let classes = lines
        .by_ref()
        .skip_while(|line| *line != "-classpath")
        .nth(1)
        .and_then(|classpath| classpath.trim_matches('"').split(SEPARATOR).next())
        .is_some_and(|first| {
            first.ends_with("/build/classes/java/main") && !first.ends_with("lib/build/classes/java/main")
        });
    let sources = lines
        .filter_map(|line| line.trim_matches('"').split_once("src/main/java/"))
        .map(|(_, source)| source)
        .collect::<Vec<_>>();
    format!("compiles {sources:?}, previous classes on the classpath: {classes}")
}

fn write(dir: &Path, file: &str, text: &str) {
    fs::write(dir.join(file), text).expect("source is writable");
}

const PROJECT: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    --- src/main/java/app/Base.java
    package app;

    public class Base {
        public int size() {
            return 1;
        }
    }
    --- src/main/java/app/User.java
    package app;

    public class User {
        public Base base() {
            return new Base();
        }
    }
    --- src/main/java/app/Caller.java
    package app;

    final class Caller {
        int call() {
            return new User().base().size();
        }
    }
    --- src/main/java/app/Alone.java
    package app;

    final class Alone {}
    --- src/main/java/app/Gone.java
    package app;

    final class Gone {}
"#};

#[test]
fn source_changes_recompile_only_dependents_like_gradle() {
    let dir = unpack(PROJECT).expect("fixture unpacks");
    let dir = dir.path();
    let mut out = vec![summary(dir), compiled(dir)];
    write(
        dir,
        "src/main/java/app/Alone.java",
        "package app;\n\nfinal class Alone {\n    int one() {\n        return 1;\n    }\n}\n",
    );
    out.extend([summary(dir), compiled(dir)]);
    write(
        dir,
        "src/main/java/app/Base.java",
        "package app;\n\npublic class Base {\n    public int size() {\n        return 22;\n    }\n}\n",
    );
    out.extend([summary(dir), compiled(dir)]);
    fs::remove_file(dir.join("src/main/java/app/Gone.java")).expect("source is removable");
    out.extend([summary(dir), compiled(dir)]);
    let mut classes = fs::read_dir(dir.join("build/classes/java/main/app"))
        .expect("classes are listed")
        .map(|entry| entry.expect("entry reads").file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    classes.sort_unstable();
    out.extend([format!("{classes:?}"), summary(dir), compiled(dir)]);
    assert_fixture_snapshot!(PROJECT, out.join("\n"));
}

const LIBRARY: &str = indoc! {r#"
    --- settings.toml
    name = "app"
    include = ["lib"]
    --- lib/build.toml
    plugins = ["java"]
    --- lib/src/main/java/lib/Greeting.java
    package lib;

    public final class Greeting {
        public static String text() {
            return "hello";
        }
    }
    --- lib/src/main/java/lib/Unused.java
    package lib;

    public final class Unused {}
    --- build.toml
    plugins = ["java"]
    [dependencies]
    implementation = [{ project = ":lib" }]
    --- src/main/java/app/Main.java
    package app;

    final class Main {
        String text() {
            return lib.Greeting.text();
        }
    }
    --- src/main/java/app/Other.java
    package app;

    final class Other {}
"#};

#[test]
fn classpath_changes_recompile_only_dependents_like_gradle() {
    let dir = unpack(LIBRARY).expect("fixture unpacks");
    let dir = dir.path();
    let greeting = "lib/src/main/java/lib/Greeting.java";
    let steps = [
        None,
        Some((
            greeting,
            "package lib;\n\npublic final class Greeting {\n    public static String text() {\n        return \"hi\";\n    }\n}\n",
        )),
        Some((
            "lib/src/main/java/lib/Unused.java",
            "package lib;\n\npublic final class Unused {\n    void use() {}\n}\n",
        )),
        Some((
            greeting,
            "package lib;\n\npublic final class Greeting {\n    public static final String NAME = \"x\";\n\n    public static String text() {\n        return \"hi\";\n    }\n}\n",
        )),
        Some((
            greeting,
            "package lib;\n\npublic final class Greeting {\n    public static final String NAME = \"yy\";\n\n    public static String text() {\n        return \"hi\";\n    }\n}\n",
        )),
    ];
    let out = steps.map(|step| {
        if let Some((file, text)) = step {
            write(dir, file, text);
        }
        let failures = summary(dir)
            .split_once('\n')
            .map_or_else(String::new, |(_, failures)| format!("\n{failures}"));
        format!("{}{failures}", compiled(dir))
    });
    assert_fixture_snapshot!(LIBRARY, out.join("\n"));
}
