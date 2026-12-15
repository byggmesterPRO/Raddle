use std::{borrow::Cow, fs, io, num::NonZeroUsize, path::Path};

use raddle_console::{ConsoleOutput, LogLevel, Output};
use raddle_exec::{Options, execute};
use raddle_model::{StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const NOTHING: &[&str] = &[];

const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

const INFO: (LogLevel, ConsoleOutput) = (LogLevel::Info, ConsoleOutput::Plain);

const COPY: &str = indoc! {r#"
    --- src/a.txt
    a
    --- build.toml
    [tasks.copy]
    type = "Copy"
    from = ["src"]
    into = "out"
    cacheable = true
    [tasks.empty]
    type = "Copy"
    from = ["missing"]
    into = "none"
    [tasks.assemble]
    depends-on = ["copy", "empty"]
"#};

fn logged(dir: &Path, options: Options, console: (LogLevel, ConsoleOutput)) -> String {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let plan = plan(&build, current, &["assemble"], NOTHING).expect("plan builds");
    let (mut out, mut err) = (Vec::new(), io::sink());
    let mut output = Output::new(console, (&mut out, &mut err), (false, false), true);
    let summary = execute(&build, &plan, options, &mut output, &mut |_, _| {}).expect("history is writable");
    let root = dunce::canonicalize(dir).expect("fixture dir resolves");
    let text = format!("{}{summary}\n", String::from_utf8_lossy(&out));
    text.replace(&*root.to_string_lossy(), "<dir>")
        .replace('\\', "/")
        .replace('\x1b', "<esc>")
        .split_inclusive([' ', '\n'])
        .map(|word| {
            let key = word.trim_end();
            if key.len() == 64 && key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                Cow::Owned(word.replace(key, "<key>"))
            } else {
                Cow::Borrowed(word)
            }
        })
        .collect()
}

#[test]
fn info_logging_explains_task_outcomes_like_gradle() {
    let dir = unpack(COPY).expect("fixture unpacks");
    let cache = unpack("--- .keep\n").expect("cache dir exists");
    let source = dir.path().join("src/a.txt");
    let run = |options, console| logged(dir.path(), options, console);
    let first = run(OPTIONS, INFO);
    let second = run(OPTIONS, INFO);
    fs::write(&source, "changed\n").expect("source is writable");
    fs::remove_file(dir.path().join("out/a.txt")).expect("output is removable");
    let outputs = run(OPTIONS, INFO);
    fs::write(&source, "again\n").expect("source is writable");
    let inputs = run(OPTIONS, INFO);
    let rerun = run(Options { rerun: true, ..OPTIONS }, INFO);
    let cached = Options {
        build_cache: Some(cache.path()),
        ..OPTIONS
    };
    let stored = run(Options { rerun: true, ..cached }, INFO);
    fs::remove_file(dir.path().join("out/a.txt")).expect("output is removable");
    let loaded = run(cached, INFO);
    let out = [first, second, outputs, inputs, rerun, stored, loaded];
    assert_fixture_snapshot!(COPY, out.join("---\n"));
}

#[test]
fn console_modes_choose_headers_and_colors_like_gradle() {
    let dir = unpack(COPY).expect("fixture unpacks");
    let modes = [ConsoleOutput::Rich, ConsoleOutput::Verbose, ConsoleOutput::Plain];
    let out = modes
        .map(|mode| format!("{mode:?}\n{}", logged(dir.path(), OPTIONS, (LogLevel::Lifecycle, mode))))
        .join("---\n");
    assert_fixture_snapshot!(COPY, out);
}
