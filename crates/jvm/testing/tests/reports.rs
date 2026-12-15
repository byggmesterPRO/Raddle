use std::{error::Error, fs, iter, path::Path, time::UNIX_EPOCH};

use raddle_testing::{assert_fixture_snapshot, indoc, unpack};
use raddle_testing_jvm::{Filter, Framework, Launched, failures, launcher, summary, verdict, write};

const CLASSES: &str = indoc! {"
    --- classes/app/Calculator.class
    --- classes/app/CalculatorTest.class
    --- classes/app/CalculatorTest$1.class
    --- classes/app/CalculatorTest$Nested.class
    --- classes/app/notes.txt
    --- classes/module-info.class
    --- classes/other/SlowTest.class
"};

#[test]
fn launcher_selects_classes_and_methods_like_gradle() {
    let dir = unpack(CLASSES).expect("fixture unpacks");
    let classes = [dir.path().join("classes")];
    let excludes = ["*Slow*".to_owned()];
    let (categories, groups) = (["app.Fast".to_owned()], ["slow".to_owned()]);
    let frameworks = [
        (Framework::JUnitPlatform, &[][..], &[][..]),
        (Framework::JUnit, &categories[..], &[][..]),
        (Framework::TestNg, &[][..], &groups[..]),
    ];
    let runs = [&[][..], &["CalculatorTest.adds", "*divides"][..], &["other.*"][..]];
    let runs = runs.into_iter().zip(frameworks).map(|(command_line, framework)| {
        let mut arguments = Vec::new();
        let selected = launcher(
            &classes,
            (Filter::new((&[], &excludes), command_line), framework),
            Path::new("reports"),
            |argument| {
                arguments.push(argument.to_string());
                Ok(())
            },
        )
        .expect("classes are scanned");
        format!("{command_line:?} selects {selected}:\n{}", arguments.join("\n"))
    });
    assert_fixture_snapshot!(CLASSES, runs.collect::<Vec<_>>().join("\n\n"));
}

const RESULTS: &str = indoc! {r#"
    --- reports/TEST-junit-jupiter.xml
    <?xml version="1.0" encoding="UTF-8"?>
    <testsuite name="JUnit Jupiter" tests="5" skipped="1" failures="1" errors="1" time="1.234" hostname="fixture-host" timestamp="2026-01-01T00:00:00">
    <properties>
    <property name="java.version" value="21"/>
    </properties>
    <testcase name="adds()" classname="app.CalculatorTest" time="0.012">
    <system-out><![CDATA[
    unique-id: [engine:junit-jupiter]/[class:app.CalculatorTest]/[method:adds()]
    display-name: adds()
    ]]></system-out>
    <system-out><![CDATA[

    ]]></system-out>
    <system-out><![CDATA[
    adding <1> & ]]]]><![CDATA[> done
    ]]></system-out>
    <system-err><![CDATA[
    warned
    ]]></system-err>
    </testcase>
    <testcase name="divides()" classname="app.CalculatorTest" time="1.2">
    <error message="broken &quot;badly&quot;" type="java.lang.IllegalStateException"><![CDATA[java.lang.IllegalStateException: broken "badly"
    	at app//app.Helper.fail(Helper.java:5)
    	at app//app.CalculatorTest.divides(CalculatorTest.java:12)
    	at java.base/jdk.internal.reflect.DirectMethodHandleAccessor.invoke(DirectMethodHandleAccessor.java:103)
    Caused by: java.lang.RuntimeException: root
    	at app//app.Helper.root(Helper.java:9)
    	... 2 more
    Caused by: java.lang.Error
    	at java.base/java.lang.Thread.run(Unknown Source)
    ]]></error>
    <system-out><![CDATA[
    unique-id: [engine:junit-jupiter]/[class:app.CalculatorTest]/[method:divides()]
    display-name: divides()
    ]]></system-out>
    </testcase>
    <testcase name="skipped()" classname="app.CalculatorTest" time="0">
    <skipped><![CDATA[void app.CalculatorTest.skipped() is @Disabled]]></skipped>
    <system-out><![CDATA[
    unique-id: [engine:junit-jupiter]/[class:app.CalculatorTest]/[method:skipped()]
    display-name: skipped()
    ]]></system-out>
    </testcase>
    <testcase name="nested()" classname="app.CalculatorTest$Inner" time="0.001">
    <failure message="expected: &lt;1&gt; but was: &lt;2&gt;" type="org.opentest4j.AssertionFailedError"><![CDATA[org.opentest4j.AssertionFailedError: expected: <1> but was: <2>
    	at app//org.junit.jupiter.api.AssertionUtils.fail(AssertionUtils.java:151)
    	at app//app.CalculatorTest$Inner$1.run(CalculatorTest.java:30)
    	at app//app.CalculatorTest$Inner.nested(CalculatorTest.java:28)
    ]]></failure>
    <system-out><![CDATA[
    unique-id: [engine:junit-jupiter]/[class:app.CalculatorTest]/[nested-class:Inner]/[method:nested()]
    display-name: nested()
    ]]></system-out>
    </testcase>
    <testcase name="works()" classname="other.SlowTest" time="2.5">
    <system-out><![CDATA[
    unique-id: [engine:junit-jupiter]/[class:other.SlowTest]/[method:works()]
    display-name: works()
    ]]></system-out>
    </testcase>
    </testsuite>
"#};

#[test]
fn results_are_logged_and_written_like_gradle() {
    let dir = unpack(RESULTS).expect("fixture unpacks");
    let launched = Launched::read(&dir.path().join("reports")).expect("results are read");
    let results = launched.parse().expect("results parse");
    let (junit, html) = (dir.path().join("test-results"), dir.path().join("html"));
    fs::create_dir_all(&junit).expect("results directory is created");
    fs::write(junit.join("TEST-stale.xml"), "").expect("stale result is written");
    write(&results, (&junit, &html), (UNIX_EPOCH, &":test")).expect("reports are written");
    let mut written = fs::read_dir(&junit)
        .expect("results are listed")
        .map(|entry| entry.expect("entry reads").file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    written.sort_unstable();
    let read = |path: &Path| fs::read_to_string(path).expect("report reads").replace("\r\n", "\n");
    let mut pages = walkdir::WalkDir::new(&html)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|extension| extension == "html"))
        .map(|entry| {
            let relative = entry.path().strip_prefix(&html).unwrap_or_else(|_| entry.path());
            format!(
                "--- {}\n{}",
                relative.display().to_string().replace('\\', "/"),
                read(entry.path())
            )
        })
        .collect::<Vec<_>>();
    pages.sort_unstable();
    let resources =
        ["css/base-style.css", "css/style.css", "js/report.js"].map(|resource| html.join(resource).is_file());
    let verdicts = [false, true].map(
        |ignore| match verdict(&results, Filter::new((&[], &[]), &[]), &html, ignore) {
            Ok(Some(warning)) => format!("warned: {warning}"),
            Ok(None) => "passed".to_owned(),
            Err(error) => format!("failed: {error}"),
        },
    );
    let empty = Launched::default();
    let nothing = empty.parse().expect("no results parse");
    let commands = ["Missing"];
    let unmatched = [Filter::new((&[], &[]), &[]), Filter::new((&[], &[]), &commands)].map(|filter| {
        verdict(&nothing, filter, &html, false).map_or_else(|error| error.to_string(), |_| String::new())
    });
    let unavailable = Launched::read(&dir.path().join("missing")).map_or_else(
        |error| {
            let causes = iter::successors(error.source(), |&cause| cause.source());
            causes.fold(error.to_string(), |text, cause| format!("{text}\n> {cause}"))
        },
        |_| String::new(),
    );
    let root = dir.path().to_string_lossy().replace('\\', "/");
    let out = [
        failures(&results).to_string(),
        summary(&results).to_string(),
        format!("{written:?}"),
        read(&junit.join("TEST-app.CalculatorTest.xml")),
        read(&junit.join("TEST-app.CalculatorTest$Inner.xml")),
        pages.join("\n"),
        format!("{resources:?}"),
        verdicts.join("\n"),
        unmatched.join("\n"),
        unavailable,
    ];
    let out = out
        .join("\n")
        .replace(&format!("file:///{}", root.trim_start_matches('/')), "file:///<dir>");
    assert_fixture_snapshot!(RESULTS, out);
}
