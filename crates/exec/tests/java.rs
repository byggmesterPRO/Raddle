mod archives;

use std::{borrow::Cow, error::Error, fmt::Write, fs, io::Read, iter, num::NonZeroUsize, path::Path};

use raddle_exec::{Options, execute};
use raddle_model::{JavaTool, StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{assert_fixture_snapshot, indoc, quietly, unpack, without_os};
use zip::ZipArchive;

use archives::{tarred, zipped};

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

fn summary(dir: &Path, requested: &[&str], excluded: &[&str]) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, requested, excluded).expect("plan builds");
    let summary =
        quietly(|output| execute(&build, &plan, OPTIONS, output, &mut |_, _| {})).expect("history is writable");
    let statistics = summary.to_string();
    summary.into_failures().iter().fold(statistics, |mut out, failure| {
        let mut causes = iter::successors(failure.source(), |&cause| cause.source());
        let written = write!(out, "\n{failure}").and_then(|()| causes.try_for_each(|cause| write!(out, "\n> {cause}")));
        written.map_or_else(|_| String::new(), |()| out)
    })
}

fn normalized(dir: &Path, text: &str) -> String {
    let root = dunce::canonicalize(dir).expect("fixture dir resolves");
    let root = root.to_string_lossy();
    let (build, _) = load(dir, StartParameter::default()).expect("build loads");
    let javadoc = build
        .tasks()
        .ids()
        .find_map(|task| build.toolchain(task).ok())
        .map(|toolchain| toolchain.tool(JavaTool::Javadoc).to_string_lossy().into_owned());
    let text = javadoc.map_or_else(|| text.to_owned(), |javadoc| text.replace(&javadoc, "<javadoc>"));
    text.replace("\r\n", "\n")
        .replace(&root.replace('\\', "\\\\"), "<dir>")
        .replace(&*root, "<dir>")
        .replace("\\\\", "/")
        .replace('\\', "/")
        .replace(';', ":")
}

fn entries(archive: &Path) -> String {
    ZipArchive::new(fs::File::open(archive).expect("archive opens"))
        .and_then(|zip| {
            zip.file_names()
                .map(|name| name.map(Cow::into_owned))
                .collect::<Result<Vec<_>, _>>()
        })
        .expect("archive reads")
        .join(" ")
}

const LIBRARY: &str = indoc! {r#"
    --- settings.toml
    name = "app"
    include = ["lib"]
    --- lib/build.toml
    plugins = ["java"]
    version = "1.0"
    --- lib/src/main/java/lib/Greeting.java
    package lib;

    public final class Greeting {
        public static String text() {
            return "hello";
        }
    }
    --- build.toml
    plugins = ["java"]
    [dependencies]
    implementation = [{ project = ":lib" }]
    --- src/main/java/app/Main.java
    package app;

    public final class Main {
        public static void main(String[] args) {
            System.out.println(lib.Greeting.text());
        }
    }
    --- src/main/resources/app.properties
    name=app
    --- src/main/resources/META-INF/MANIFEST.MF
    Ignored: true
"#};

#[test]
fn java_plugin_compiles_and_jars_like_gradle() {
    let dir = unpack(LIBRARY).expect("fixture unpacks");
    let built = summary(dir.path(), &["build"], &[]);
    let arguments = fs::read_to_string(dir.path().join("build/tmp/compileJava/java-compiler-args.txt"))
        .expect("arguments are written");
    let root = dir.path().to_string_lossy().replace('\\', "\\\\");
    let arguments = arguments.replace(&root, "<dir>").replace("\\\\", "/");
    let version = arguments.lines().nth(1).unwrap_or_default().to_owned();
    let arguments = arguments.replace(&format!("\n{version}\n"), "\n<version>\n");
    let mut manifest = String::new();
    ZipArchive::new(fs::File::open(dir.path().join("build/libs/app.jar")).expect("jar opens"))
        .expect("jar reads")
        .by_name("META-INF/MANIFEST.MF")
        .expect("manifest exists")
        .read_to_string(&mut manifest)
        .expect("manifest reads");
    let unchanged = summary(dir.path(), &["build"], &[]);
    let out = [
        built,
        arguments,
        format!("app.jar: {}", entries(&dir.path().join("build/libs/app.jar"))),
        format!(
            "lib-1.0.jar: {}",
            entries(&dir.path().join("lib/build/libs/lib-1.0.jar"))
        ),
        format!("manifest: {manifest:?}"),
        unchanged,
    ];
    assert_fixture_snapshot!(LIBRARY, out.join("\n"));
}

const BROKEN: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    [tasks.compileJava]
    options = { compiler-args = ["-Xlint:all"] }
    [tasks.compileTestJava]
    options = { compiler-args = ["-J-Xmx1g"] }
    --- src/main/java/Broken.java
    class Broken { int x = ; }
    --- src/test/java/Test.java
    class Test {}
"#};

#[test]
fn compiler_failures_and_rejected_arguments_fail_like_gradle() {
    let dir = unpack(BROKEN).expect("fixture unpacks");
    let compile = summary(dir.path(), &["compileJava"], &[]);
    let rejected = summary(dir.path(), &["compileTestJava"], &["compileJava"]);
    let empty = summary(dir.path(), &["processResources"], &[]);
    assert_fixture_snapshot!(
        BROKEN,
        [compile, rejected, format!("processResources [{empty}]")].join("\n")
    );
}

const STALE: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    --- src/main/java/One.java
    class One {}
    --- src/main/java/Two.java
    class Two {}
"#};

#[test]
fn compile_deletes_only_its_previous_outputs_like_gradle() {
    let dir = unpack(STALE).expect("fixture unpacks");
    let classes = dir.path().join("build/classes/java/main");
    let first = summary(dir.path(), &["compileJava"], &[]);
    fs::write(classes.join("Foreign.txt"), "kept").expect("foreign file is written");
    fs::remove_file(dir.path().join("src/main/java/Two.java")).expect("source is removable");
    let second = summary(dir.path(), &["compileJava"], &[]);
    let mut left = fs::read_dir(&classes)
        .expect("classes are listed")
        .map(|entry| entry.expect("entry reads").file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    left.sort_unstable();
    assert_fixture_snapshot!(STALE, format!("{first}\n{second}\n{left:?}"));
}

const COMPATIBILITY: &str = indoc! {r#"
    --- settings.toml
    name = "compat"
    --- build.toml
    plugins = ["java"]
    [java]
    source-compatibility = 10
    target-compatibility = "11"
    [tasks.compileTestJava]
    options = { release = 17 }
    --- src/main/java/Main.java
    public final class Main {}
    --- src/test/java/MainTest.java
    final class MainTest {
        Main main;
    }
"#};

#[test]
fn release_and_compatibility_reach_javac_and_jvm_attributes_like_gradle() {
    let dir = unpack(COMPATIBILITY).expect("fixture unpacks");
    let (build, current) = load(dir.path(), StartParameter::default()).expect("build loads");
    let configurations = build.configurations();
    let attributes = configurations.of(current).filter_map(|id| {
        let configuration = &configurations[id];
        configuration
            .attributes()
            .iter()
            .find(|(name, _)| name == "org.gradle.jvm.version")
            .map(|(_, value)| format!("{}: {value:?}", configuration.name()))
    });
    let built = summary(dir.path(), &["compileTestJava"], &[]);
    let arguments = ["compileJava", "compileTestJava"].map(|task| {
        let file = dir.path().join("build/tmp").join(task).join("java-compiler-args.txt");
        normalized(dir.path(), &fs::read_to_string(file).expect("arguments are written"))
    });
    let out = attributes.chain([built]).chain(arguments).collect::<Vec<_>>();
    assert_fixture_snapshot!(COMPATIBILITY, out.join("\n"));
}

const RELEASE_TWICE: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    [tasks.compileJava]
    options = { release = 17, compiler-args = ["--release", "17"] }
    --- src/main/java/Main.java
    class Main {}
"#};

const UNKNOWN_VERSION: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    [java]
    source-compatibility = "x"
"#};

const WITHOUT_JAVA: &str = indoc! {r#"
    --- build.toml
    plugins = ["base"]
    [java]
    target-compatibility = 17
"#};

#[test]
fn java_extension_and_release_errors_match_gradle() {
    let fixtures = [RELEASE_TWICE, UNKNOWN_VERSION, WITHOUT_JAVA];
    let out = fixtures.map(|fixture| {
        let dir = unpack(fixture).expect("fixture unpacks");
        load(dir.path(), StartParameter::default()).map_or_else(
            |error| error.to_string(),
            |_| summary(dir.path(), &["compileJava"], &[]),
        )
    });
    assert_fixture_snapshot!(&fixtures.join("\n"), out.join("\n"));
}

const DOCUMENTED: &str = indoc! {r#"
    --- settings.toml
    name = "docs"
    --- gradle.properties
    version = 1.0
    --- build.toml
    plugins = ["java"]
    [java]
    with-javadoc-jar = true
    with-sources-jar = true
    --- src/main/java/docs/Greeting.java
    package docs;

    /** Greets the caller. */
    public final class Greeting {
        private Greeting() {}

        /** Returns the greeting. @return the greeting */
        public static String text() {
            return "hello";
        }
    }
    --- src/main/resources/docs.properties
    name=docs
"#};

#[test]
fn javadoc_and_documentation_jars_run_like_gradle() {
    let dir = unpack(DOCUMENTED).expect("fixture unpacks");
    let built = summary(dir.path(), &["assemble"], &[]);
    let options =
        fs::read_to_string(dir.path().join("build/tmp/javadoc/javadoc.options")).expect("options are written");
    let javadoc = entries(&dir.path().join("build/libs/docs-1.0-javadoc.jar"));
    let unchanged = summary(dir.path(), &["javadoc"], &[]);
    let out = [
        built,
        normalized(dir.path(), &options),
        format!(
            "documented: {}",
            javadoc.split(' ').any(|entry| entry == "docs/Greeting.html")
        ),
        format!(
            "docs-1.0-sources.jar: {}",
            entries(&dir.path().join("build/libs/docs-1.0-sources.jar"))
        ),
        unchanged,
    ];
    assert_fixture_snapshot!(DOCUMENTED, out.join("\n"));
}

const UNDOCUMENTED: &str = indoc! {r#"
    --- build.toml
    plugins = ["java"]
    [tasks.javadoc]
    title = ""
    --- src/main/java/Broken.java
    /** See {@link Missing}. */
    public final class Broken {}
"#};

#[test]
fn javadoc_failures_name_the_options_file_like_gradle() {
    let dir = unpack(UNDOCUMENTED).expect("fixture unpacks");
    let failed = summary(dir.path(), &["javadoc"], &[]);
    let options =
        fs::read_to_string(dir.path().join("build/tmp/javadoc/javadoc.options")).expect("options are written");
    let out = [failed, options].map(|text| normalized(dir.path(), &text));
    assert_fixture_snapshot!(UNDOCUMENTED, out.join("\n"));
}

const APPLICATION: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    include = ["lib"]
    --- lib/build.toml
    plugins = ["java"]
    version = "1.0"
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
    main-class = "app.Main"
    application-default-jvm-args = ["-Dsuffix=!", "-Dtricky=a'b\"c$d`e%f\\\"g"]
    [dependencies]
    implementation = [{ project = ":lib" }]
    [tasks.run]
    args = ["world"]
    --- src/main/java/app/Main.java
    package app;

    import java.nio.file.Files;
    import java.nio.file.Path;

    public final class Main {
        public static void main(String[] args) throws Exception {
            String text = lib.Greeting.text() + " " + args[0] + System.getProperty("suffix");
            Files.writeString(Path.of("ran.txt"), text + " " + System.getProperty("tricky"));
        }
    }
"#};

#[test]
fn application_plugin_runs_and_writes_start_scripts_like_gradle() {
    let dir = unpack(APPLICATION).expect("fixture unpacks");
    let ran = summary(dir.path(), &["run"], &[]);
    let output = fs::read_to_string(dir.path().join("ran.txt")).expect("the application ran");
    let scripts = summary(dir.path(), &["startScripts"], &[]);
    let unix = fs::read_to_string(dir.path().join("build/scripts/demo")).expect("unix script is written");
    let windows = fs::read_to_string(dir.path().join("build/scripts/demo.bat")).expect("windows script is written");
    let unchanged = summary(dir.path(), &["startScripts"], &[]);
    let out = [
        ran,
        output,
        scripts,
        unchanged,
        format!(
            "windows script uses CRLF: {}",
            !windows.replace("\r\n", "").contains('\n')
        ),
        unix,
        windows.replace("\r\n", "\n"),
    ];
    assert_fixture_snapshot!(APPLICATION, out.join("\n"));
}

const UNNAMED: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    --- build.toml
    plugins = ["application"]
"#};

#[test]
fn run_without_main_class_fails_like_gradle() {
    let dir = unpack(UNNAMED).expect("fixture unpacks");
    assert_fixture_snapshot!(UNNAMED, summary(dir.path(), &["run"], &[]));
}

const LAZY: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    --- gradle.properties
    systemProp.app.main=app.Main
    --- build.toml
    plugins = ["application"]
    [application]
    main-class = { environment-variable = "RADDLE_UNSET_MAIN_CLASS", or-else = { system-property = "app.main" } }
    [tasks.run]
    args = ["world"]
    [tasks.startScripts]
    main-class = { file-contents = "main.txt", or-else = "app.Fallback" }
    [tasks.missing]
    type = "JavaExec"
    main-class = { gradle-property = "missing.main" }
    --- src/main/java/app/Main.java
    package app;

    import java.nio.file.Files;
    import java.nio.file.Path;

    public final class Main {
        public static void main(String[] args) throws Exception {
            Files.writeString(Path.of("ran.txt"), "hello " + args[0]);
        }
    }
"#};

#[test]
fn lazy_main_classes_resolve_when_the_tasks_run_like_gradle() {
    let dir = unpack(LAZY).expect("fixture unpacks");
    let main = dir.path().join("main.txt");
    let script = || {
        let unix = fs::read_to_string(dir.path().join("build/scripts/demo")).expect("unix script is written");
        unix.lines()
            .filter(|line| line.contains("app."))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n")
    };
    fs::write(&main, "app.Main").expect("main class file is written");
    let ran = summary(dir.path(), &["run"], &[]);
    let output = fs::read_to_string(dir.path().join("ran.txt")).expect("the application ran");
    let written = summary(dir.path(), &["startScripts"], &[]);
    let first = script();
    let unchanged = summary(dir.path(), &["startScripts"], &[]);
    fs::write(&main, "app.Other").expect("main class file is rewritten");
    let changed = summary(dir.path(), &["startScripts"], &[]);
    let second = script();
    fs::remove_file(&main).expect("main class file is removed");
    let removed = summary(dir.path(), &["startScripts"], &[]);
    let fallback = script();
    let missing = summary(dir.path(), &["missing"], &[]);
    let out = [
        ran, output, written, first, unchanged, changed, second, removed, fallback, missing,
    ];
    assert_fixture_snapshot!(LAZY, out.join("\n"));
}

const DISTRIBUTED: &str = indoc! {r#"
    --- settings.toml
    name = "demo"
    include = ["lib"]
    --- lib/build.toml
    plugins = ["java"]
    version = "1.0"
    --- lib/src/main/java/lib/Greeting.java
    package lib;

    public final class Greeting {}
    --- build.toml
    plugins = ["application"]
    version = "2.0"
    [application]
    main-class = "app.Main"
    [dependencies]
    implementation = [{ project = ":lib" }]
    --- src/dist/LICENSE
    license
    --- src/main/java/app/Main.java
    package app;

    public final class Main {
        public static void main(String[] args) {}
    }
"#};

#[test]
fn application_distribution_bundles_jars_and_scripts_like_gradle() {
    let dir = unpack(DISTRIBUTED).expect("fixture unpacks");
    let built = summary(dir.path(), &["distZip", "distTar", "installDist"], &[]);
    let installed = dir.path().join("build/install/demo");
    let mut files = fs::read_dir(installed.join("lib"))
        .expect("lib is installed")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    files.sort();
    fs::remove_dir_all(installed.join("lib")).expect("lib is removable");
    let guarded = summary(dir.path(), &["installDist"], &[]);
    let out = [
        built,
        zipped(&dir.path().join("build/distributions/demo-2.0.zip")),
        tarred(&dir.path().join("build/distributions/demo-2.0.tar")),
        format!("installed lib: {}", files.join(" ")),
        normalized(dir.path(), &guarded),
    ];
    assert_fixture_snapshot!(DISTRIBUTED, out.join("\n"));
}

const UNMATCHED: &str = indoc! {r#"
    --- gradle.properties
    org.gradle.java.installations.auto-detect=false
    org.gradle.java.installations.auto-download=false
    --- build.toml
    plugins = ["java"]
    [java]
    toolchain = { language-version = 47, vendor = { matching = "nobody" } }
    --- src/main/java/app/Main.java
    package app;

    final class Main {}
"#};

#[test]
fn missing_toolchains_fail_the_task_like_gradle() {
    let dir = unpack(UNMATCHED).expect("fixture unpacks");
    assert_fixture_snapshot!(UNMATCHED, without_os(&summary(dir.path(), &["compileJava"], &[])));
}

fn entry(archive: &Path, name: &str) -> String {
    let mut text = String::new();
    ZipArchive::new(fs::File::open(archive).expect("archive opens"))
        .expect("archive reads")
        .by_name(name)
        .expect("entry exists")
        .read_to_string(&mut text)
        .expect("entry reads");
    text
}

const WEB: &str = indoc! {r#"
    --- settings.toml
    name = "shop"
    include = ["api", "lib"]
    --- api/build.toml
    plugins = ["java"]
    version = "1.0"
    --- api/src/main/java/api/Api.java
    package api;

    public interface Api {}
    --- lib/build.toml
    plugins = ["java"]
    version = "1.0"
    --- lib/src/main/java/lib/Greeting.java
    package lib;

    public final class Greeting {}
    --- build.toml
    plugins = ["war"]
    version = "2.0"
    [dependencies]
    implementation = [{ project = ":lib" }]
    providedCompile = [{ project = ":api" }]
    [tasks.war]
    web-xml = "config/shop-web.xml"
    --- config/shop-web.xml
    <web-app/>
    --- src/main/java/shop/Servlet.java
    package shop;

    public final class Servlet {}
    --- src/main/resources/shop.properties
    name=shop
    --- src/main/webapp/index.html
    <html></html>
    --- src/main/webapp/WEB-INF/jboss-web.xml
    <jboss-web/>
"#};

#[test]
fn war_plugin_packages_classes_libraries_and_web_app_like_gradle() {
    let dir = unpack(WEB).expect("fixture unpacks");
    let built = summary(dir.path(), &["assemble"], &[]);
    let archive = dir.path().join("build/libs/shop-2.0.war");
    let out = [
        built,
        zipped(&archive),
        format!("web.xml: {:?}", entry(&archive, "WEB-INF/web.xml")),
        summary(dir.path(), &["war"], &[]),
    ];
    assert_fixture_snapshot!(WEB, out.join("\n"));
}

const ENTERPRISE: &str = indoc! {r#"
    --- settings.toml
    name = "suite"
    include = ["beans", "util"]
    --- beans/build.toml
    plugins = ["java"]
    version = "1.0"
    --- beans/src/main/java/beans/Bean.java
    package beans;

    public final class Bean {}
    --- util/build.toml
    plugins = ["java"]
    --- util/src/main/java/util/Strings.java
    package util;

    public final class Strings {}
    --- build.toml
    plugins = ["ear"]
    description = "Suite & modules"
    [dependencies]
    deploy = [{ project = ":beans" }, { files = ["modules/shop.war"] }]
    earlib = [{ project = ":util" }]
    [tasks.ear.deployment-descriptor]
    application-name = "suite"
    initialize-in-order = true
    modules = [{ path = "beans-1.0.jar", type = "java" }]
    security-roles = [{ role-name = "admin", description = "Administrators" }]
    [tasks.legacyEar]
    type = "Ear"
    archive-base-name = "legacy"
    lib-dir-name = "APP-INF/lib"
    deployment-descriptor = { version = "1.3" }
    --- modules/shop.war
    war
    --- src/main/application/META-INF/jboss-app.xml
    <jboss-app/>
"#};

#[test]
fn ear_plugin_packages_modules_libraries_and_descriptor_like_gradle() {
    let dir = unpack(ENTERPRISE).expect("fixture unpacks");
    let built = summary(dir.path(), &["assemble", "legacyEar"], &[]);
    let [suite, legacy] = ["suite.ear", "legacy.ear"].map(|name| dir.path().join("build/libs").join(name));
    let out = [
        built,
        zipped(&suite),
        entry(&suite, "META-INF/application.xml"),
        zipped(&legacy),
        entry(&legacy, "META-INF/application.xml"),
    ];
    assert_fixture_snapshot!(ENTERPRISE, out.join("\n"));
}

const DESCRIBED: &str = indoc! {r#"
    --- settings.toml
    name = "described"
    --- build.toml
    plugins = ["ear"]
    [tasks.ear]
    generate-deployment-descriptor = true
    --- src/main/application/META-INF/APPLICATION.xml
    <application/>
    --- src/main/application/notes.txt
    notes
"#};

#[test]
fn ear_keeps_an_existing_descriptor_like_gradle() {
    let dir = unpack(DESCRIBED).expect("fixture unpacks");
    let built = summary(dir.path(), &["ear"], &[]);
    let out = [built, zipped(&dir.path().join("build/libs/described.ear"))];
    assert_fixture_snapshot!(DESCRIBED, out.join("\n"));
}
