use std::{
    fs, io,
    num::NonZeroUsize,
    path::{MAIN_SEPARATOR, Path},
    thread,
    time::Duration,
};

use crossbeam_channel::bounded;
use parking_lot::Mutex;
use raddle_continuous::{Exit, Waiting, Watching};
use raddle_exec::{Options, Outcome, execute_reading};
use raddle_model::{Path as TaskPath, StartParameter, load};
use raddle_plan::plan;
use raddle_testing::{indoc, quietly, unpack};
use tempfile::TempDir;

type Edit = fn(&Path) -> io::Result<()>;

const NOTHING: Edit = |_| Ok(());
const QUIET: Duration = Duration::from_millis(100);
/// How long nothing has to happen, and how long something may take.
const CALM: Duration = Duration::from_millis(1500);
const PATIENCE: Duration = Duration::from_secs(30);
const SHELL: &str = if cfg!(windows) {
    r#""cmd", "/c""#
} else {
    r#""sh", "-c""#
};
const EXCLUDED: [&str; 0] = [];
const OPTIONS: Options = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: false,
};

const PROJECT: &str = indoc! {r#"
    --- settings.toml
    name = "app"
    include = ["lib"]
    --- lib/build.toml
    [tasks.pack]
    type = "Copy"
    from = ["src"]
    into = "packed"
    [tasks.outside]
    type = "Copy"
    from = ["../docs"]
    into = "outside"
    [tasks.cased]
    type = "Copy"
    from = ["SRC"]
    into = "cased"
    --- libs/local.jar
    jar
    --- lib/src/lib.txt
    1
    --- build.toml
    [tasks.docs]
    type = "Copy"
    inputs = ["docs/**/*.txt"]
    from = ["seed"]
    into = "out/docs"
    [tasks.site]
    type = "Copy"
    from = ["out", { outputs = ":lib:pack" }]
    into = "site"
    depends-on = ["docs"]
    [tasks.mirror]
    type = "Copy"
    from = ["docs/a.txt"]
    into = "docs/copies"
    [tasks.mirrored]
    type = "Copy"
    from = ["docs"]
    into = "all"
    depends-on = ["mirror"]
    [tasks.check]
    command = ["raddle-has-no-such-command"]
    inputs = ["docs/deep"]
    outputs = ["checked"]
    [tasks.halfway]
    command = [SHELL, "mkdir half & echo 1 > half/way.txt & exit 1"]
    inputs = ["docs/b.txt"]
    outputs = ["half"]
    [tasks.after]
    type = "Copy"
    from = [{ outputs = "halfway" }]
    into = "never"
    [tasks.twice]
    type = "Copy"
    from = ["docs"]
    into = "again"
    depends-on = ["docs"]
    [tasks.jars]
    type = "Copy"
    from = [{ configuration = "jars" }]
    into = "copied"
    [configurations.jars]
    [dependencies]
    jars = [{ files = ["libs/local.jar"] }]
    [tasks.idle]
    --- seed/s.txt
    1
    --- docs/a.txt
    1
    --- docs/b.txt
    1
    --- docs/deep/c.txt
    1
"#};

fn unpacked() -> TempDir {
    unpack(&PROJECT.replace("SHELL", SHELL)).expect("fixture unpacks")
}

/// Builds and waits: `during` runs as the first task ends and `edit` as the build does.
fn built(
    dir: &Path,
    task: &str,
    (during, edit): (impl FnOnce(), impl FnOnce()),
    wait: impl FnOnce(Result<Waiting<'_>, Exit>),
) {
    let (build, current) = load(dir, StartParameter::default()).expect("build loads");
    let requested = [task];
    let plan = plan(&build, current, &requested, &EXCLUDED).expect("plan builds");
    let watching = Watching::start(&build, QUIET).expect("the projects are watched");
    let reads = Mutex::default();
    let mut during = Some(during);
    let mut listener = |_: &TaskPath, outcome: Option<Outcome>| {
        if outcome.is_some() {
            during.take().into_iter().for_each(|during| during());
        }
    };
    let summary = quietly(|output| execute_reading(&build, &plan, OPTIONS, (output, &mut listener), Some(&reads)))
        .expect("history is writable");
    let fails = [":check", ":after"].contains(&task);
    assert_eq!(summary.is_success(), !fails, "{:?}", summary.into_failures());
    edit();
    wait(watching.ran(&build, reads.into_inner()));
}

/// What the wait after a build reports, or nothing when it does not end.
fn reported(dir: &Path, task: &str, edits: (Edit, Edit), patience: Duration) -> Vec<String> {
    let dir = &dunce::canonicalize(dir).expect("directory exists");
    let mut lines = Vec::new();
    let edit = |edit: Edit| move || edit(dir).expect("files change");
    built(dir, task, (edit(edits.0), edit(edits.1)), |waiting| {
        let waiting = waiting.unwrap_or_else(|exit| panic!("{exit}"));
        let (keep, cancelled) = bounded(0);
        let (ended, end) = bounded::<()>(0);
        thread::scope(|scope| {
            scope.spawn(move || {
                end.recv_timeout(patience).unwrap_or_default();
                drop(keep);
            });
            let shown = waiting
                .changed(&cancelled)
                .map_or_else(String::new, |changes| changes.to_string());
            drop(ended);
            let prefix = format!("{}{MAIN_SEPARATOR}", dir.display());
            lines.extend(shown.lines().map(|line| line.replace(&prefix, "").replace('\\', "/")));
        });
    });
    lines.sort_unstable();
    lines
}

fn expect(dir: &Path, task: &str, edit: Edit, expected: &[&str]) {
    let patience = if expected.is_empty() { CALM } else { PATIENCE };
    assert_eq!(reported(dir, task, (NOTHING, edit), patience), expected, "{task}");
}

fn check(task: &str, edit: Edit, expected: &[&str]) {
    expect(unpacked().path(), task, edit, expected);
}

#[test]
fn a_file_unlike_the_one_the_build_saw_ends_the_wait() {
    check(
        ":docs",
        |dir| fs::write(dir.join("docs/a.txt"), "changed"),
        &["modified: docs/a.txt"],
    );
    check(
        ":docs",
        |dir| fs::write(dir.join("docs/new.txt"), "1"),
        &["new file: docs/new.txt"],
    );
    check(
        ":docs",
        |dir| fs::remove_file(dir.join("docs/b.txt")),
        &["deleted: docs/b.txt"],
    );
    check(
        ":site",
        |dir| fs::write(dir.join("lib/src/lib.txt"), "changed"),
        &["modified: lib/src/lib.txt"],
    );
}

#[test]
fn directories_that_move_count_as_the_files_in_them() {
    check(
        ":docs",
        |dir| fs::rename(dir.join("docs/deep"), dir.join("docs/moved")),
        &["deleted: docs/deep/c.txt", "new file: docs/moved/c.txt"],
    );
    check(
        ":docs",
        |dir| fs::rename(dir.join("docs/deep"), dir.join("elsewhere")),
        &["deleted: docs/deep/c.txt"],
    );
    check(
        ":docs",
        |dir| fs::remove_dir_all(dir.join("docs/deep")),
        &["deleted: docs/deep/c.txt"],
    );
}

#[test]
fn what_the_build_itself_writes_does_not_end_the_wait() {
    check(":site", NOTHING, &[]);
    let dir = unpacked();
    (0..3).for_each(|_| expect(dir.path(), ":mirrored", NOTHING, &[]));
}

#[test]
fn what_a_failed_task_leaves_does_not_end_the_wait_but_a_fix_does() {
    let dir = unpacked();
    (0..3).for_each(|_| expect(dir.path(), ":after", NOTHING, &[]));
    expect(
        dir.path(),
        ":after",
        |dir| fs::write(dir.join("docs/b.txt"), "fixed"),
        &["modified: docs/b.txt"],
    );
}

#[test]
fn a_file_changed_between_the_tasks_that_read_it_ends_the_wait() {
    let dir = unpacked();
    let during: Edit = |dir| fs::write(dir.join("docs/a.txt"), "changed");
    assert_eq!(
        reported(dir.path(), ":twice", (during, NOTHING), PATIENCE),
        ["modified: docs/a.txt"]
    );
    expect(dir.path(), ":twice", NOTHING, &[]);
}

#[test]
fn inputs_count_however_the_build_spells_them() {
    check(":lib:outside", NOTHING, &[]);
    check(
        ":lib:outside",
        |dir| fs::remove_file(dir.join("docs/b.txt")),
        &["deleted: lib/../docs/b.txt"],
    );
    check(
        ":jars",
        |dir| fs::write(dir.join("libs/local.jar"), "new"),
        &["modified: libs/local.jar"],
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn inputs_count_in_another_case_where_the_file_system_takes_it() {
    check(":lib:cased", NOTHING, &[]);
    check(
        ":lib:cased",
        |dir| fs::write(dir.join("lib/src/lib.txt"), "changed"),
        &["modified: lib/SRC/lib.txt"],
    );
}

#[test]
fn a_file_a_task_writes_and_another_reads_ends_the_wait_once_it_is_edited() {
    check(
        ":mirrored",
        |dir| fs::write(dir.join("docs/copies/a.txt"), "by hand"),
        &["modified: docs/copies/a.txt"],
    );
}

#[test]
fn a_directory_that_comes_back_ends_the_wait_also_after_a_failed_build() {
    [":docs", ":mirrored", ":check"].iter().for_each(|task| {
        let dir = unpacked();
        let dir = dir.path();
        expect(
            dir,
            task,
            |dir| fs::rename(dir.join("docs/deep"), dir.join("aside")),
            &["deleted: docs/deep/c.txt"],
        );
        expect(
            dir,
            task,
            |dir| fs::rename(dir.join("aside"), dir.join("docs/deep")),
            &["new file: docs/deep/c.txt"],
        );
        expect(dir, task, NOTHING, &[]);
    });
}

#[test]
fn what_no_planned_task_reads_does_not_end_the_wait() {
    check(
        ":docs",
        |dir| {
            fs::write(dir.join("README.md"), "notes")?;
            fs::write(dir.join("docs/notes.md"), "notes")?;
            fs::write(dir.join("lib/src/lib.txt"), "changed")?;
            fs::write(dir.join("docs/a.txt.swp"), "swap")
        },
        &[],
    );
    check(
        ":docs",
        |dir| {
            fs::write(dir.join("docs/temporary.txt"), "1")?;
            fs::remove_file(dir.join("docs/temporary.txt"))
        },
        &[],
    );
}

#[test]
fn only_the_first_changes_are_shown() {
    let write: Edit = |dir| {
        ["w", "x", "y", "z"]
            .iter()
            .try_for_each(|name| fs::write(dir.join(format!("docs/{name}.txt")), "1"))
    };
    let lines = reported(unpacked().path(), ":docs", (NOTHING, write), PATIENCE);
    assert_eq!(lines[0], "and some more changes");
    assert_eq!(lines.len(), 4);
}

#[test]
fn tasks_without_inputs_end_the_continuous_build() {
    built(unpacked().path(), ":idle", (|| {}, || {}), |waiting| {
        assert!(matches!(waiting, Err(Exit::NoInputs)));
    });
}
