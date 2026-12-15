use std::{
    convert::Infallible,
    hash::{Hash, Hasher},
};

use raddle_copy::{Contents, Kind, Select};
use raddle_model::{Action, Copied, FilePattern, FileSource};

#[derive(Default)]
struct Recorder(Vec<u8>);

impl Hasher for Recorder {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        0
    }
}

fn encoded(action: &Action) -> Vec<u8> {
    let mut recorder = Recorder::default();
    action.hash(&mut recorder);
    recorder.0
}

fn pattern(path: &str) -> FilePattern {
    FilePattern::try_from(path.to_owned()).expect("path is a valid pattern")
}

fn copy(from: &[&str], into: &str) -> Action {
    let mut contents = Contents::new();
    let sources = from
        .iter()
        .map(|path| Ok::<_, Infallible>(FileSource::Pattern(pattern(path))));
    contents
        .push((String::new(), Select::All), (None, None), sources)
        .expect("sources are infallible");
    Action::Copy(Copied {
        contents,
        into: pattern(into),
        kind: Kind::Copy,
        classifier: None,
        installation: None,
        descriptor: None,
    })
}

#[test]
fn action_encoding_is_prefix_free() {
    let longer = encoded(&copy(&["a", "b"], "b"));
    let shorter = encoded(&copy(&["a"], "b"));
    assert_ne!(longer, shorter);
    assert!(!longer.starts_with(&shorter));
}
