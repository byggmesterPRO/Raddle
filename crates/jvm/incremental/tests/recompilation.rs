use std::{
    env::{self, consts::EXE_EXTENSION},
    fs, iter,
    path::{Path, PathBuf},
    process::Command,
};

use bumpalo::Bump;
use raddle_java_incremental::{Analyzer, ClassSet, Previous, Source, store};
use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

const KEY: [u8; 32] = [7; 32];
const UNCHANGED: [u8; 32] = [0; 32];
const CHANGED: [u8; 32] = [1; 32];

const SOURCES: &str = indoc! {r"
    --- a/Base.java
    package a;

    public class Base {
        public int size() {
            return 1;
        }
    }

    final class Helper {
        static int one() {
            return 1;
        }
    }
    --- a/User.java
    package a;

    public class User {
        public Base base() {
            return new Base();
        }
    }
    --- a/Caller.java
    package a;

    final class Caller {
        int call() {
            return new User().base().size() + Helper.one();
        }
    }
    --- a/Alone.java
    package a;

    final class Alone {
        private final Runnable task = () -> {};
    }
    --- a/Constants.java
    package a;

    public final class Constants {
        public static final int LIMIT = 3;
    }
    --- a/Inline.java
    package a;

    final class Inline {
        int limit() {
            return Constants.LIMIT;
        }
    }
    --- a/Marker.java
    package a;

    import java.lang.annotation.Retention;
    import java.lang.annotation.RetentionPolicy;

    @Retention(RetentionPolicy.SOURCE)
    @interface Marker {}
    --- a/Outer.java
    package a;

    public class Outer {
        public static final class Inner {
            public static final int SIZE = 4;
        }
    }
    --- a/Sized.java
    package a;

    final class Sized {
        int size() {
            return Outer.Inner.SIZE;
        }
    }
"};

const FILES: [&str; 9] = [
    "a/Alone.java",
    "a/Base.java",
    "a/Caller.java",
    "a/Constants.java",
    "a/Inline.java",
    "a/Marker.java",
    "a/Outer.java",
    "a/Sized.java",
    "a/User.java",
];

fn javac() -> PathBuf {
    env::var_os("JAVA_HOME")
        .map_or_else(
            || PathBuf::from("javac"),
            |home| Path::new(&home).join("bin").join("javac"),
        )
        .with_extension(EXE_EXTENSION)
}

fn sources<'a>(names: &[&'a str], changed: &str) -> Vec<Source<'a>> {
    names
        .iter()
        .map(|&name| Source::new(name, if name == changed { CHANGED } else { UNCHANGED }))
        .collect()
}

fn recompiled(bytes: &[u8], classpath: &ClassSet<'_>, names: &[&str], changed: &str) -> String {
    let sources = sources(names, changed);
    let previous = Previous::decode(bytes, &KEY, &KEY).expect("previous compilation decodes");
    match previous.recompilation(classpath, &sources, false) {
        Err(cause) => format!("Full recompilation is required because {cause}."),
        Ok(recompilation) => {
            let compiled = names
                .iter()
                .zip(&sources)
                .filter(|(_, source)| recompilation.compiles(source))
                .map(|(name, _)| *name)
                .collect::<Vec<_>>();
            format!("compiles {compiled:?} of {} classes", recompilation.classes())
        }
    }
}

fn located(bytes: &[u8], names: &[&str]) -> bool {
    Previous::decode(bytes, &KEY, &KEY)
        .expect("previous compilation decodes")
        .locates(&sources(names, ""))
}

#[test]
fn source_changes_recompile_dependents_like_gradle() {
    let dir = unpack(SOURCES).expect("fixture unpacks");
    let compiled = Command::new(javac())
        .current_dir(dir.path())
        .args(["-d", "out"])
        .args(FILES)
        .status()
        .expect("javac runs");
    assert!(compiled.success(), "javac compiles the fixture");
    let arena = Bump::new();
    let mut analyzer = Analyzer::new(&arena);
    let output = analyzer.output(&dir.path().join("out"), |_, _, _| {});
    let classpath = analyzer.classpath(iter::empty());
    let data = dir.path().join("previous-compilation-data.bin");
    store(
        &data,
        (&KEY, &KEY),
        &sources(&FILES, ""),
        (&output, None),
        analyzer.classpath(iter::empty()),
    )
    .expect("previous compilation is stored");
    let bytes = fs::read(&data).expect("previous compilation reads");
    let removed = &FILES[1..];
    let added = [&FILES[..], &["a/Extra.java"]].concat();
    let out = [
        format!("unchanged: {}", recompiled(&bytes, &classpath, &FILES, "")),
        format!(
            "a/Base.java modified: {}",
            recompiled(&bytes, &classpath, &FILES, "a/Base.java")
        ),
        format!(
            "a/Alone.java modified: {}",
            recompiled(&bytes, &classpath, &FILES, "a/Alone.java")
        ),
        format!(
            "a/Constants.java modified: {}",
            recompiled(&bytes, &classpath, &FILES, "a/Constants.java")
        ),
        format!(
            "a/Marker.java modified: {}",
            recompiled(&bytes, &classpath, &FILES, "a/Marker.java")
        ),
        format!(
            "a/Outer.java modified: {}",
            recompiled(&bytes, &classpath, &FILES, "a/Outer.java")
        ),
        format!("a/Alone.java removed: {}", recompiled(&bytes, &classpath, removed, "")),
        format!("a/Extra.java added: {}", recompiled(&bytes, &classpath, &added, "")),
        format!("located: {}", located(&bytes, &FILES)),
        format!("located under a wrong root: {}", located(&bytes, &["main/a/Base.java"])),
    ];
    assert_fixture_snapshot!(SOURCES, out.join("\n"));
}
