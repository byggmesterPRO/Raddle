use std::fmt::Write as _;
use std::{
    ffi::OsString,
    fs,
    path::{MAIN_SEPARATOR, Path},
};

use raddle_configuration_cache::{Request, probe};
use raddle_console::{ConsoleOutput, LogLevel, Output};
use raddle_model::{Property, StartParameter, load};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const BUILD: &str = indoc! {r#"
    --- settings.toml
    name = "app"
    include = ["lib"]
    --- build.toml
    [tasks.build]
    depends-on = [":lib:build"]
    --- gradle.properties
    version=1.0
    --- lib/build.toml
    [tasks.build]
    --- home/init.d/a.toml
    [allprojects.properties]
    flavor = "plain"
"#};

type Pairs<'p> = &'p [(&'p str, &'p str)];

struct Inputs<'p> {
    home: &'p Path,
    environment: Pairs<'p>,
    system: Pairs<'p>,
    project: Pairs<'p>,
    refresh: bool,
}

impl<'p> Inputs<'p> {
    const fn new(home: &'p Path) -> Self {
        Self {
            home,
            environment: &[],
            system: &[],
            project: &[],
            refresh: false,
        }
    }

    fn parameter(&self) -> StartParameter<'p> {
        let owned = |pairs: Pairs| -> Vec<Property> {
            pairs
                .iter()
                .map(|&(name, value)| (name.to_owned(), value.to_owned()))
                .collect()
        };
        let environment = self
            .environment
            .iter()
            .map(|&(name, value)| (OsString::from(name), OsString::from(value)));
        StartParameter::new(Some(self.home), environment, owned(self.system), owned(self.project))
            .offline(false, self.refresh)
    }
}

fn run(root: &Path, tasks: &[&str], inputs: &Inputs) -> String {
    let tasks = tasks.iter().map(|&task| task.to_owned()).collect::<Vec<_>>();
    let (build, current) = load(root, inputs.parameter()).expect("build loads");
    let request = Request {
        current,
        tasks: &tasks,
        excluded: &[],
    };
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let (order, action) = {
        let mut output = Output::new(
            (LogLevel::Lifecycle, ConsoleOutput::Plain),
            (&mut stdout, &mut stderr),
            (false, false),
            false,
        );
        let mut work = Vec::new();
        let probed = probe(&build, request, &mut work, &mut output).expect("cache is probed");
        let (plan, action) = probed
            .plan(&build, || raddle_plan::plan(&build, current, &tasks, &[] as &[&str]))
            .expect("task graph is calculated");
        let order = plan
            .tasks()
            .iter()
            .map(|&task| build.tasks().path(task).to_string())
            .collect::<Vec<_>>()
            .join(" ");
        (order, action)
    };
    format!("{}{action}\n  tasks: {order}\n", String::from_utf8_lossy(&stdout)).replace(MAIN_SEPARATOR, "/")
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).expect("fixture file is written");
}

fn remove(path: &Path) {
    fs::remove_file(path).expect("fixture file is removed");
}

#[test]
fn entries_are_reused_until_a_configuration_input_changes() {
    let dir = unpack(BUILD).expect("fixture unpacks");
    let root = dunce::canonicalize(dir.path()).expect("fixture dir exists");
    let (home, other) = (root.join("home"), root.join("other"));
    let plain = Inputs::new(&home);
    let added = Inputs {
        project: &[("a", "1"), ("b", "1"), ("d", "1")],
        ..Inputs::new(&home)
    };
    let changed = Inputs {
        project: &[("a", "2"), ("b", "2"), ("c", "1")],
        ..Inputs::new(&home)
    };
    let system = Inputs {
        system: &[("org.gradle.project.s", "1")],
        ..changed
    };
    let environment = Inputs {
        environment: &[("ORG_GRADLE_PROJECT_e", "1")],
        ..system
    };
    let refresh = Inputs {
        refresh: true,
        ..environment
    };
    let moved = Inputs {
        home: &other,
        ..environment
    };
    let steps = [
        ("first run", run(&root, &["build"], &plain)),
        ("second run", run(&root, &["build"], &plain)),
        ("build.toml edited", {
            write(
                &root.join("build.toml"),
                "[tasks.build]\ndepends-on = [\":lib:build\"]\n[tasks.check]\n",
            );
            run(&root, &["build"], &plain)
        }),
        ("gradle.properties removed", {
            remove(&root.join("gradle.properties"));
            run(&root, &["build"], &plain)
        }),
        ("init script added", {
            write(
                &home.join("init.d/b.toml"),
                "[allprojects.properties]\nshade = \"dark\"\n",
            );
            run(&root, &["build"], &plain)
        }),
        ("init script edited", {
            write(
                &home.join("init.d/a.toml"),
                "[allprojects.properties]\nflavor = \"spicy\"\n",
            );
            run(&root, &["build"], &plain)
        }),
        ("first init script removed", {
            remove(&home.join("init.d/a.toml"));
            run(&root, &["build"], &plain)
        }),
        ("project properties added", run(&root, &["build"], &added)),
        ("project properties changed", run(&root, &["build"], &changed)),
        ("system property added", run(&root, &["build"], &system)),
        ("environment variable added", run(&root, &["build"], &environment)),
        ("dependencies refreshed", run(&root, &["build"], &refresh)),
        ("user home moved", run(&root, &["build"], &moved)),
        ("other tasks requested", run(&root, &["help"], &moved)),
    ];
    let transcript = steps.iter().fold(String::new(), |mut all, (title, out)| {
        write!(all, "> {title}\n{out}").expect("writing to a string");
        all
    });
    assert_fixture_snapshot!(BUILD, transcript);
}
