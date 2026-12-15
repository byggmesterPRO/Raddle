use std::{error::Error, fmt::Write, fs, iter, num::NonZeroUsize, path::Path};

use raddle_console::{ConsoleOutput, LogLevel, Output};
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
    let out = summary.into_failures().iter().fold(statistics, |mut out, failure| {
        let mut causes = iter::successors(failure.source(), |&cause| cause.source());
        let written = write!(out, "\n{failure}").and_then(|()| causes.try_for_each(|cause| write!(out, "\n> {cause}")));
        written.map_or_else(|_| String::new(), |()| out)
    });
    normalized(dir, &out)
}

fn normalized(dir: &Path, text: &str) -> String {
    let root = dunce::canonicalize(dir).expect("fixture dir resolves");
    let root = root.to_string_lossy().replace('\\', "/");
    let text = text
        .replace("\r\n", "\n")
        .replace(&format!("file:///{}", root.trim_start_matches('/')), "file:///<dir>")
        .replace(&root, "<dir>");
    match text.split_once("</a> at ") {
        Some((before, after)) => format!("{before}</a> at <date>{}", &after[after.find("</p>").unwrap_or(0)..]),
        None => text,
    }
}

fn report(dir: &Path, file: &str) -> String {
    let text = fs::read_to_string(dir.join(file)).expect("report is written");
    let text = normalized(dir, &text);
    match text
        .split_once(r#"timestamp=""#)
        .and_then(|(head, rest)| Some((head, rest.split_once('"')?.1)))
    {
        Some((head, tail)) => format!(r#"{head}timestamp="<timestamp>"{tail}"#),
        None => text,
    }
}

const CALCULATOR: &str = indoc! {r##"
    --- src/main/java/app/Calculator.java
    package app;

    public final class Calculator {
        public static int add(int left, int right) {
            return left + right;
        }
    }
    --- src/test/java/app/CalculatorTest.java
    package app;

    public class CalculatorTest {
        public void adds() {
            System.out.println("adding <1> & 2");
            if (Calculator.add(1, 2) != 3) {
                throw new AssertionError("wrong sum");
            }
        }

        public void compares() {
            throw new AssertionError("expected: <1> but was: <2>");
        }

        public void divides() {
            throw new IllegalStateException("broken", new RuntimeException("root"));
        }

        public void ignoredForNow() {
        }
    }
    --- src/main/java/org/junit/platform/console/ConsoleLauncher.java
    package org.junit.platform.console;

    import java.io.ByteArrayOutputStream;
    import java.io.PrintStream;
    import java.lang.reflect.InvocationTargetException;
    import java.lang.reflect.Method;
    import java.lang.reflect.Modifier;
    import java.nio.charset.StandardCharsets;
    import java.nio.file.Files;
    import java.nio.file.Path;
    import java.nio.file.Paths;
    import java.util.ArrayList;
    import java.util.Arrays;
    import java.util.Comparator;
    import java.util.List;
    import java.util.regex.Pattern;

    public final class ConsoleLauncher {
        public static void main(String[] args) throws Exception {
            Path reports = null;
            Pattern methods = Pattern.compile(".*");
            List<String> classes = new ArrayList<>();
            for (String arg : args) {
                if (arg.startsWith("--reports-dir=")) {
                    reports = Paths.get(arg.substring("--reports-dir=".length()));
                } else if (arg.startsWith("--include-methodname=")) {
                    methods = Pattern.compile(arg.substring("--include-methodname=".length()));
                } else if (arg.startsWith("--select-class=")) {
                    classes.add(arg.substring("--select-class=".length()));
                }
            }
            System.err.println("WARNING: the fake launcher writes to standard error");
            StringBuilder cases = new StringBuilder();
            int failed = 0;
            for (String name : classes) {
                Class<?> type = Class.forName(name);
                Method[] declared = type.getDeclaredMethods();
                Arrays.sort(declared, Comparator.comparing(Method::getName));
                for (Method method : declared) {
                    int modifiers = method.getModifiers();
                    if (Modifier.isStatic(modifiers) || !Modifier.isPublic(modifiers)
                            || !methods.matcher(name + "#" + method.getName()).matches()) {
                        continue;
                    }
                    cases.append("<testcase name=\"").append(method.getName()).append("()\" classname=\"")
                        .append(name).append("\" time=\"0.005\">\n");
                    if (method.getName().startsWith("ignored")) {
                        cases.append("<skipped><![CDATA[ignored]]></skipped>\n</testcase>\n");
                        continue;
                    }
                    PrintStream original = System.out;
                    ByteArrayOutputStream captured = new ByteArrayOutputStream();
                    System.setOut(new PrintStream(captured, true, "UTF-8"));
                    try {
                        method.invoke(type.getConstructor().newInstance());
                    } catch (InvocationTargetException e) {
                        failed++;
                        Throwable error = e.getCause();
                        String element = error instanceof AssertionError ? "failure" : "error";
                        cases.append("<").append(element).append(" message=\"").append(escape(error.getMessage()))
                            .append("\" type=\"").append(error.getClass().getName()).append("\"><![CDATA[")
                            .append(trace(error, name)).append("]]></").append(element).append(">\n");
                    } finally {
                        System.setOut(original);
                    }
                    cases.append("<system-out><![CDATA[\nunique-id: [engine:junit-jupiter]\ndisplay-name: ")
                        .append(method.getName()).append("()\n]]></system-out>\n");
                    String out = captured.toString("UTF-8");
                    if (!out.isEmpty()) {
                        System.out.print(out);
                        cases.append("<system-out><![CDATA[\n\n]]></system-out>\n<system-out><![CDATA[\n")
                            .append(out).append("\n]]></system-out>\n");
                    }
                    cases.append("</testcase>\n");
                }
            }
            System.out.println("Failures (" + failed + "):");
            Files.createDirectories(reports);
            String xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
                + "<testsuite name=\"JUnit Jupiter\" hostname=\"fixture-host\" time=\"0.1\">\n" + cases + "</testsuite>\n";
            Files.write(reports.resolve("TEST-junit-jupiter.xml"), xml.getBytes(StandardCharsets.UTF_8));
            System.exit(failed > 0 ? 1 : 0);
        }

        private static String escape(String text) {
            return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
        }

        private static String trace(Throwable error, String name) {
            StringBuilder text = new StringBuilder(error.toString());
            for (StackTraceElement frame : error.getStackTrace()) {
                if (frame.getClassName().startsWith(name)) {
                    text.append("\n\tat ").append(frame);
                }
            }
            if (error.getCause() != null) {
                text.append("\nCaused by: ").append(error.getCause()).append("\n\t... 1 more");
            }
            return text.append('\n').toString();
        }
    }
"##};

#[test]
fn test_task_runs_the_junit_platform_and_reports_like_gradle() {
    let fixture = format!("--- build.toml\nplugins = [\"java\"]\n{CALCULATOR}");
    let dir = unpack(&fixture).expect("fixture unpacks");
    let failed = summary(dir.path(), &["test"]);
    let xml = report(dir.path(), "build/test-results/test/TEST-app.CalculatorTest.xml");
    let html = report(dir.path(), "build/reports/tests/test/index.html");
    let filtered = summary(
        dir.path(),
        &["test", "--tests", "*adds", "--tests", "CalculatorTest.adds"],
    );
    let filtered_xml = report(dir.path(), "build/test-results/test/TEST-app.CalculatorTest.xml");
    let unchanged = summary(
        dir.path(),
        &["test", "--tests", "*adds", "--tests", "CalculatorTest.adds"],
    );
    let missing = summary(dir.path(), &["test", "--tests", "Missing"]);
    let stale = dir
        .path()
        .join("build/test-results/test/TEST-app.CalculatorTest.xml")
        .exists();
    let out = [
        failed,
        xml,
        html,
        filtered,
        filtered_xml,
        unchanged,
        missing,
        format!("stale results removed: {}", !stale),
    ];
    assert_fixture_snapshot!(&fixture, out.join("\n"));
}

#[test]
fn ignored_failures_and_filters_pass_check_like_gradle() {
    let fixture = format!(
        "--- build.toml\nplugins = [\"java\"]\n[tasks.test]\nignore-failures = true\nfilter = {{ exclude-tests-matching = [\"*ForNow\"] }}\n{CALCULATOR}"
    );
    let dir = unpack(&fixture).expect("fixture unpacks");
    let checked = summary(dir.path(), &["check"]);
    let xml = report(dir.path(), "build/test-results/test/TEST-app.CalculatorTest.xml");
    let unchanged = summary(dir.path(), &["check"]);
    let missing = summary(dir.path(), &["test", "--tests", "Missing", "--rerun"]);
    assert_fixture_snapshot!(&fixture, [checked, xml, unchanged, missing].join("\n"));
}

#[test]
fn test_events_and_summary_reach_the_console_like_gradle() {
    let fixture = format!("--- build.toml\nplugins = [\"java\"]\n{CALCULATOR}");
    let dir = unpack(&fixture).expect("fixture unpacks");
    let (build, current) = load(dir.path(), StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, &["test"], &[] as &[&str]).expect("plan builds");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let console = (LogLevel::Lifecycle, ConsoleOutput::Plain);
    {
        let mut output = Output::new(console, (&mut out, &mut err), (false, false), false);
        execute(&build, &plan, OPTIONS, &mut output, &mut |_, _| {}).expect("history is writable");
    }
    let [out, err] = [out, err].map(|bytes| normalized(dir.path(), &String::from_utf8_lossy(&bytes)));
    assert_fixture_snapshot!(&fixture, format!("--- stdout\n{out}\n--- stderr\n{err}"));
}
