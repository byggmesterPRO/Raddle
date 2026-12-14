use std::{
    fmt::{self, Display},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use bumpalo::{Bump, collections::String as ArenaString};
use glob::Pattern;
use raddle_console::LogLevel;
use raddle_deps::{File as Root, Session};
use raddle_java_incremental::{Analyzer, Cause, ClassSet, Previous, Recompilation, Source, store};
use raddle_model::{Action, Build, Compile, FilePattern, TaskId, TaskSpec};
use raddle_plan::NodeId;

use super::{
    ActionError, Record, Shared, Snapshot,
    config::{
        MILLIS_PER_HOUR, MILLIS_PER_MINUTE, MILLIS_PER_SECOND, PREVIOUS_COMPILATION_DATA, RECURSIVE,
        TEMPORARY_DIRECTORY, UNIX_SEPARATOR,
    },
    fingerprint,
    javac::{self, Setup},
    spawn,
};

struct Sources<'a> {
    paths: Vec<PathBuf>,
    digests: Vec<Source<'a>>,
    inferred: bool,
}

pub fn run(
    (context, (dir, task, spec)): ((&Build, &Session), (&Path, TaskId, &TaskSpec)),
    (record, snapshot, rerun): (Option<&Record>, &Snapshot, bool),
    (compile, action): (&Compile, &Action),
    (node, shared): (NodeId, Shared<'_, '_>),
) -> Result<bool, ActionError> {
    let started = Instant::now();
    let setup = javac::setup(context, dir, task, compile)?;
    let name = context.0.tasks().path(task).name().unwrap_or_default();
    let temporary = dir.join(TEMPORARY_DIRECTORY).join(name);
    let data = temporary.join(PREVIOUS_COMPILATION_DATA);
    let arena = Bump::new();
    let bytes = fs::read(&data).ok();
    let sources = sources(&arena, context, dir, compile, shared)?;
    let keys = (action, compile.processors.as_slice());
    let toolchain = (setup.javac.as_path(), setup.language);
    let configuration = *fingerprint::configuration(context, dir, keys, toolchain, shared.files)?.as_bytes();
    let current = fingerprint::outputs(dir, spec, shared.files)?;
    let produced = fingerprint::produced(&current);
    let previous = record
        .filter(|record| !rerun && snapshot.incremental(record, &current))
        .ok_or(Cause::Unavailable)
        .and_then(|_| bytes.as_deref().ok_or(Cause::Missing))
        .and_then(|bytes| Previous::decode(bytes, &configuration, &produced));
    let mut analyzer = Analyzer::new(&arena);
    let mut classpath = None;
    let decision = decide(
        previous,
        (&sources, &setup),
        (&mut analyzer, &mut classpath),
        (shared, node, started),
    );
    let javac = (&setup, temporary.as_path(), compile.arguments.as_slice());
    let process = (dir, spec.timeout(), node);
    match decision {
        None => {
            fingerprint::clean(dir, record)?;
            fingerprint::remove(&temporary, &data)?;
            let all = sources.paths.iter().map(PathBuf::as_path);
            compiled(javac, (all, false), process, shared)?;
        }
        Some(recompilation) => {
            let dirs = [
                Some(setup.destination.as_path()),
                setup.generated.as_deref(),
                setup.headers.as_deref(),
            ];
            recompilation.delete(dirs.into_iter().flatten(), fingerprint::remove)?;
            let mut selected = sources
                .paths
                .iter()
                .zip(&sources.digests)
                .filter(|(_, source)| recompilation.compiles(source))
                .map(|(path, _)| path.as_path())
                .peekable();
            if selected.peek().is_none() {
                let analysis = verbose(started.elapsed());
                shared.log(
                    node,
                    format_args!("None of the classes needs to be compiled! Analysis took {analysis}. \n"),
                );
                let (output, classpath) = recompilation.into_analysis();
                let outputs = fingerprint::produced(&fingerprint::outputs(dir, spec, shared.files)?);
                return store(&data, (&configuration, &outputs), &sources.digests, &output, classpath)
                    .map(|()| false)
                    .map_err(|source| ActionError::Write { path: data, source });
            }
            fingerprint::remove(&temporary, &data)?;
            let result = compiled(javac, (selected, true), process, shared);
            let (classes, elapsed) = (recompilation.classes(), verbose(started.elapsed()));
            shared.log(
                node,
                format_args!("Incremental compilation of {classes} classes completed in {elapsed}.\n"),
            );
            result?;
        }
    }
    let analyzed = Instant::now();
    let output = analyzer.output(&setup.destination);
    let elapsed = verbose(analyzed.elapsed());
    shared.log(
        node,
        format_args!("Class dependency analysis for incremental compilation took {elapsed}.\n"),
    );
    let classpath = classpath.unwrap_or_else(|| snapshot_of(&mut analyzer, &setup.classpath, shared, node));
    let outputs = fingerprint::produced(&fingerprint::outputs(dir, spec, shared.files)?);
    store(&data, (&configuration, &outputs), &sources.digests, &output, classpath)
        .map(|()| true)
        .map_err(|source| ActionError::Write { path: data, source })
}

fn decide<'a>(
    previous: Result<Previous<'a>, Cause<'a>>,
    (sources, setup): (&Sources<'a>, &Setup),
    (analyzer, classpath): (&mut Analyzer<'a>, &mut Option<ClassSet<'a>>),
    (shared, node, started): (Shared<'_, '_>, NodeId, Instant),
) -> Option<Recompilation<'a>> {
    let cause = match previous {
        Err(cause) => cause,
        Ok(previous) if sources.inferred && previous.locates(&sources.digests) => {
            let current = classpath.insert(snapshot_of(analyzer, &setup.classpath, shared, node));
            let processors = !setup.processors.is_empty();
            return match previous.recompilation(current, &sources.digests, processors) {
                Ok(recompilation) => Some(recompilation),
                Err(cause) => {
                    let analysis = verbose(started.elapsed());
                    shared.log(
                        node,
                        format_args!("Full recompilation is required because {cause}. Analysis took {analysis}.\n"),
                    );
                    None
                }
            };
        }
        Ok(_) => Cause::Roots,
    };
    shared.log(node, format_args!("Full recompilation is required because {cause}.\n"));
    None
}

fn compiled<'p>(
    (setup, temporary, arguments): (&'p Setup, &Path, &[String]),
    (sources, incremental): (impl Iterator<Item = &'p Path>, bool),
    (dir, timeout, node): (&Path, Option<Duration>, NodeId),
    shared: Shared<'_, '_>,
) -> Result<bool, ActionError> {
    let process = javac::command(setup, temporary, arguments, sources, incremental)?;
    spawn(
        (process, &setup.javac.display()),
        dir,
        (timeout, node, LogLevel::Quiet),
        shared,
        |code| ActionError::Compilation { code },
    )
}

fn snapshot_of<'a>(
    analyzer: &mut Analyzer<'a>,
    entries: &[PathBuf],
    shared: Shared<'_, '_>,
    node: NodeId,
) -> ClassSet<'a> {
    let started = Instant::now();
    let snapshot = analyzer.classpath(entries);
    let elapsed = verbose(started.elapsed());
    shared.log(
        node,
        format_args!("Created classpath snapshot for incremental compilation in {elapsed}.\n"),
    );
    snapshot
}

fn sources<'a>(
    arena: &'a Bump,
    context: (&Build, &Session),
    dir: &Path,
    compile: &Compile,
    shared: Shared<'_, '_>,
) -> Result<Sources<'a>, ActionError> {
    let mut inferred = true;
    let mut found = Vec::new();
    fingerprint::roots(context, dir, &compile.source)?
        .into_iter()
        .try_for_each(|root| {
            let base = match &root {
                Root::Pattern(base, pattern) => root_of(base, pattern),
                Root::Path(_) => None,
            };
            fingerprint::files([root])?.into_iter().try_for_each(|path| {
                let relative = base
                    .as_deref()
                    .and_then(|base| path.strip_prefix(base).ok())
                    .and_then(|relative| text(arena, relative));
                inferred &= relative.is_some();
                let digest = fingerprint::digest(&path, shared.files)?;
                found.push((path, Source::new(relative.unwrap_or_default(), digest)));
                Ok::<_, ActionError>(())
            })
        })?;
    found.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    found.dedup_by(|(left, _), (right, _)| left == right);
    let (paths, digests) = found.into_iter().unzip();
    Ok(Sources {
        paths,
        digests,
        inferred,
    })
}

fn root_of(base: &Path, pattern: &FilePattern) -> Option<PathBuf> {
    let text = Path::new(pattern.as_ref());
    if pattern.is_path() {
        return Some(base.join(text));
    }
    let mut components = text.components().rev();
    let file = components.next()?.as_os_str();
    let recursive = components.next()?.as_os_str() == RECURSIVE && file != RECURSIVE;
    let root = components.rev().collect::<PathBuf>();
    let literal = root.components().all(|component| {
        let part = component.as_os_str().to_string_lossy();
        Pattern::escape(&part) == part
    });
    (recursive && literal).then(|| base.join(root))
}

fn text<'a>(arena: &'a Bump, path: &Path) -> Option<&'a str> {
    let mut text = ArenaString::new_in(arena);
    path.components().try_for_each(|component| {
        if !text.is_empty() {
            text.push(UNIX_SEPARATOR);
        }
        text.push_str(component.as_os_str().to_str()?);
        Some(())
    })?;
    (!text.is_empty()).then(|| text.into_bump_str())
}

fn verbose(duration: Duration) -> impl Display {
    let millis = duration.as_millis();
    fmt::from_fn(move |f| {
        if millis > MILLIS_PER_HOUR {
            write!(f, "{} hrs ", millis / MILLIS_PER_HOUR)?;
        }
        if millis > MILLIS_PER_MINUTE {
            write!(f, "{} mins ", (millis % MILLIS_PER_HOUR) / MILLIS_PER_MINUTE)?;
        }
        write!(f, "{:?} secs", (millis % MILLIS_PER_MINUTE) as f64 / MILLIS_PER_SECOND)
    })
}
