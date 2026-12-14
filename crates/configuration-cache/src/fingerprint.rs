use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
};

use blake3::Hasher;
use raddle_model::{Build, Input, Relation};
use strum::IntoEnumIterator;

use super::{
    config::GRADLE_PROPERTIES_PREFIX,
    key::{count, put},
    reason::{Changes, Listed, Reason, Snapshot},
    record::{FileState, InputFile, Reader, Record},
};

pub enum Checked<'a> {
    Valid,
    Invalid(Reason<'a>),
    Unknown,
}

pub fn write<W: Write>(out: W, build: &Build) -> postcard::Result<W> {
    let out = build.properties().inputs(build.projects()).try_fold(out, record)?;
    postcard::to_io(&Record::TaskGraph(graph(build)), out)
}

pub fn check<'a>(bytes: &'a [u8], build: &'a Build) -> Checked<'a> {
    checked(bytes, build).unwrap_or(Checked::Unknown)
}

fn checked<'a>(bytes: &'a [u8], build: &'a Build) -> postcard::Result<Checked<'a>> {
    let mut current = build.properties().inputs(build.projects());
    let mut reader = Reader::new(bytes);
    while !reader.is_empty() {
        let reason = match reader.take::<Record>()? {
            Record::InputFile(InputFile { file, state }) => {
                let now = FileState::of(Path::new(&*file));
                (now != state).then_some(Reason::File(file, now))
            }
            Record::TaskGraph(hash) if hash == graph(build) => None,
            Record::TaskGraph(_) => return Ok(Checked::Unknown),
            record => compare(record, current.next(), &mut reader)?,
        };
        if let Some(reason) = reason {
            return Ok(Checked::Invalid(reason));
        }
    }
    Ok(Checked::Valid)
}

fn graph(build: &Build) -> [u8; 32] {
    let (tasks, projects) = (build.tasks(), build.projects());
    let mut hasher = Hasher::new();
    tasks.ids().for_each(|task| {
        put(&mut hasher, AsRef::<str>::as_ref(tasks.path(task)).as_bytes());
        Relation::iter().for_each(|relation| {
            let related = tasks.related(task, relation);
            count(&mut hasher, related.len());
            related.iter().for_each(|&other| count(&mut hasher, usize::from(other)));
        });
    });
    projects.ids().for_each(|project| {
        let defaults = projects.default_tasks(project);
        count(&mut hasher, defaults.len());
        defaults.iter().for_each(|name| put(&mut hasher, name.as_bytes()));
    });
    *hasher.finalize().as_bytes()
}

fn record<W: Write>(out: W, input: Input<'_>) -> postcard::Result<W> {
    match input {
        Input::UserHome(home) => postcard::to_io(
            &Record::GradleEnvironment(home.map(Path::to_string_lossy).as_deref()),
            out,
        ),
        Input::ProjectProperties(values) => {
            snapshot(out, &Record::StartParameterProjectProperties(values.len()), values)
        }
        Input::SystemProperties(prefix, values) => {
            snapshot(out, &Record::SystemPropertiesPrefixedBy(prefix, values.len()), values)
        }
        Input::EnvironmentVariables(prefix, values) => snapshot(
            out,
            &Record::EnvironmentVariablesPrefixedBy(prefix, values.len()),
            values,
        ),
        Input::InitScripts(scripts) => scripts.iter().try_fold(
            postcard::to_io(&Record::InitScripts(scripts.len()), out)?,
            |out, script| postcard::to_io(&InputFile::of(script), out),
        ),
        Input::File(file) => postcard::to_io(&Record::InputFile(InputFile::of(&file)), out),
    }
}

fn snapshot<W: Write>(out: W, header: &Record<'_>, values: &BTreeMap<String, String>) -> postcard::Result<W> {
    values
        .iter()
        .try_fold(postcard::to_io(header, out)?, |out, pair| postcard::to_io(&pair, out))
}

fn compare<'a>(
    record: Record<'a>,
    input: Option<Input<'a>>,
    reader: &mut Reader<'a>,
) -> postcard::Result<Option<Reason<'a>>> {
    let mut properties = |snapshot: Snapshot<'a>, prefix: &'a str, count: usize, now: &'a BTreeMap<String, String>| {
        reader.pairs(count).map(|old| {
            let changes = Changes { prefix, old, now };
            changes.differ().then_some(Reason::Properties(snapshot, changes))
        })
    };
    match (record, input) {
        (Record::GradleEnvironment(home), Some(Input::UserHome(now))) => {
            Ok((home != now.map(Path::to_string_lossy).as_deref()).then_some(Reason::UserHome))
        }
        (Record::StartParameterProjectProperties(count), Some(Input::ProjectProperties(now))) => {
            properties(Snapshot::Gradle, GRADLE_PROPERTIES_PREFIX, count, now)
        }
        (Record::SystemPropertiesPrefixedBy(prefix, count), Some(Input::SystemProperties(_, now))) => {
            properties(Snapshot::System(prefix), prefix, count, now)
        }
        (Record::EnvironmentVariablesPrefixedBy(prefix, count), Some(Input::EnvironmentVariables(_, now))) => {
            properties(Snapshot::Environment(prefix), prefix, count, now)
        }
        (Record::InitScripts(count), Some(Input::InitScripts(now))) => init_scripts(reader, count, now),
        _ => Err(postcard::Error::DeserializeBadEncoding),
    }
}

fn init_scripts<'a>(reader: &mut Reader<'a>, count: usize, now: &'a [PathBuf]) -> postcard::Result<Option<Reason<'a>>> {
    let stopped = (0..count)
        .map(|_| reader.take::<InputFile>())
        .enumerate()
        .find_map(|(index, previous)| match previous {
            Ok(previous)
                if now
                    .get(index)
                    .is_some_and(|script| FileState::of(script) == previous.state) =>
            {
                None
            }
            previous => Some(previous.map(|previous| (index, previous))),
        })
        .transpose()?;
    Ok(match stopped {
        None => now.get(count).map(|script| Reason::InitScripts {
            script: script.to_string_lossy(),
            more: now.len() - count - 1,
            listed: Listed::Added,
        }),
        Some((index, previous)) => Some(match now.get(index) {
            None => Reason::InitScripts {
                script: previous.file,
                more: count - index - 1,
                listed: Listed::Removed,
            },
            Some(script) if previous.file == script.to_string_lossy() => Reason::InitScript(previous.file),
            Some(script) => Reason::InitScriptContent(index + 1, script.to_string_lossy()),
        }),
    })
}
