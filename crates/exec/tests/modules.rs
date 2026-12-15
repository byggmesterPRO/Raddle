use std::{error::Error, fmt::Write, fs, iter, num::NonZeroUsize, path::Path};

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

fn summary(dir: &Path, requested: &[&str]) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, requested, &[] as &[&str]).expect("plan builds");
    let summary =
        quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
    let statistics = summary.to_string();
    summary.into_failures().iter().fold(statistics, |mut out, failure| {
        let mut causes = iter::successors(failure.source(), |&cause| cause.source());
        let written = write!(out, "\n{failure}").and_then(|()| causes.try_for_each(|cause| write!(out, "\n> {cause}")));
        written.map_or_else(|_| String::new(), |()| out)
    })
}

fn normalized(dir: &Path, file: &Path) -> String {
    let root = dunce::canonicalize(dir).expect("fixture dir resolves");
    let root = root.to_string_lossy();
    fs::read_to_string(file)
        .expect("arguments are written")
        .replace("\r\n", "\n")
        .replace(&root.replace('\\', "\\\\"), "<dir>")
        .replace(&*root, "<dir>")
        .replace("\\\\", "/")
        .replace('\\', "/")
        .replace(';', ":")
}

const MODULAR: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    include = ["lib"]
    --- lib/build.toml
    plugins = ["java"]
    version = "1.0"
    [tasks.compileJava]
    options = { release = 17 }
    --- lib/src/main/java/module-info.java
    module lib {
        exports lib;
    }
    --- lib/src/main/java/lib/Greeting.java
    package lib;

    public final class Greeting {
        public static String text() {
            return "hello";
        }
    }
    --- build.toml
    plugins = ["application"]
    [application]
    main-module = "app"
    main-class = "app.Main"
    [dependencies]
    implementation = [{ project = ":lib" }]
    [tasks.compileJava]
    options = { release = 17, java-module-version = "2.0" }
    --- src/main/java/module-info.java
    /** The application module. */
    module app {
        requires lib;
        exports app;
    }
    --- src/main/java/app/Main.java
    package app;

    import java.nio.file.Files;
    import java.nio.file.Path;

    /** Runs as a module. */
    public final class Main {
        /** Writes the greeting. */
        public static void main(String[] args) throws Exception {
            String module = Main.class.getModule().getDescriptor().toNameAndVersion();
            Files.writeString(Path.of("ran.txt"), lib.Greeting.text() + " from " + module);
        }
    }
"#};

#[test]
fn modules_reach_javac_javadoc_and_java_like_gradle() {
    let dir = unpack(MODULAR).expect("fixture unpacks");
    let built = summary(dir.path(), &["run", "javadoc"]);
    let output = fs::read_to_string(dir.path().join("ran.txt")).expect("the module ran");
    let [arguments, options] = ["compileJava/java-compiler-args.txt", "javadoc/javadoc.options"]
        .map(|file| normalized(dir.path(), &dir.path().join("build/tmp").join(file)));
    let out = [built, output, arguments, options];
    assert_fixture_snapshot!(MODULAR, out.join("\n"));
}
