use std::{
    fs,
    path::{Path, PathBuf},
    process::Command as Process,
    time::Instant,
};

use bumpalo::{Bump, collections::String as ArenaString};
use glob::Pattern;
use raddle_deps::{File as Root, Session};
use raddle_java_incremental::{Analyzer, Cause, ClassSet, Previous, Recompilation, Source, store};
use raddle_model::{Build, Compile, FilePattern};
use raddle_plan::NodeId;
use raddle_text::verbose;

use super::{
    ActionError, Shared, TaskRun,
    config::{PREVIOUS_COMPILATION_DATA, TEMPORARY_DIRECTORY, UNIX_SEPARATOR},
    fingerprint,
    javac::{self, Setup},
};

struct Sources<'a> {
    paths: Vec<PathBuf>,
    digests: Vec<Source<'a>>,
    inferred: bool,
}

enum Decision<'a> {
    Full,
    Incremental(Recompilation<'a>, Previous<'a>),
}

pub fn run(
    unit: &TaskRun<'_>,
    compile: &Compile,
    rerun: bool,
    shared: Shared<'_, '_>,
    spawn: impl FnOnce(Process, &Path) -> Result<bool, ActionError>,
) -> Result<bool, ActionError> {
    let started = Instant::now();
    let context = (unit.build, unit.session);
    let setup = javac::setup(context, unit.dir, compile)?;
    let temporary = unit
        .dir
        .join(TEMPORARY_DIRECTORY)
        .join(unit.task.name().unwrap_or_default());
    let data = temporary.join(PREVIOUS_COMPILATION_DATA);
    let arena = Bump::new();
    let bytes = fs::read(&data).ok();
    let sources = sources(&arena, context, unit.dir, compile, shared)?;
    let configuration = *fingerprint::configuration(context, unit.dir, unit.action, &compile.processors, shared.files)?
        .as_bytes();
    let outputs = || fingerprint::outputs(unit.dir, unit.spec, shared.files).map(|outputs| *outputs.hash.as_bytes());
    let previous = match unit.previous.filter(|_| !rerun) {
        Some(record) if record.outputs == outputs()? => bytes
            .as_deref()
            .and_then(|bytes| Previous::decode(bytes, &configuration, &record.outputs)),
        _ => None,
    };
    let mut analyzer = Analyzer::new(&arena);
    let mut classpath = None;
    let decision = decide(
        previous,
        &sources,
        &setup,
        (&mut analyzer, &mut classpath),
        (shared, unit.node, started),
    );
    let did_work = match decision {
        Decision::Full => {
            fingerprint::clean(unit.dir, unit.previous)?;
            fingerprint::remove(&temporary, &data)?;
            let all = sources.paths.iter().map(PathBuf::as_path);
            spawn(
                javac::command(&setup, &temporary, &compile.arguments, all, false)?,
                &setup.javac,
            )?
        }
        Decision::Incremental(recompilation, previous) => {
            let dirs = [Some(setup.destination.as_path()), setup.generated.as_deref(), setup.headers.as_deref()];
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
                shared.info(
                    unit.node,
                    format_args!("None of the classes needs to be compiled! Analysis took {analysis}. "),
                );
                return previous
                    .store(&data, (&configuration, &outputs()?), &sources.digests)
                    .map(|()| false)
                    .map_err(|source| ActionError::Write { path: data, source });
            }
            fingerprint::remove(&temporary, &data)?;
            let compiled = javac::command(&setup, &temporary, &compile.arguments, selected, true)
                .and_then(|process| spawn(process, &setup.javac));
            let (classes, elapsed) = (recompilation.classes(), verbose(started.elapsed()));
            shared.info(
                unit.node,
                format_args!("Incremental compilation of {classes} classes completed in {elapsed}."),
            );
            compiled?
        }
    };
    let analyzed = Instant::now();
    let output = analyzer.output(&setup.destination);
    let elapsed = verbose(analyzed.elapsed());
    shared.info(
        unit.node,
        format_args!("Class dependency analysis for incremental compilation took {elapsed}."),
    );
    let classpath = classpath.unwrap_or_else(|| snapshot(&mut analyzer, &setup.classpath, shared, unit.node));
    store(&data, (&configuration, &outputs()?), &sources.digests, &output, classpath)
        .map(|()| did_work)
        .map_err(|source| ActionError::Write { path: data, source })
}

fn decide<'a>(
    previous: Option<Previous<'a>>,
    sources: &Sources<'a>,
    setup: &Setup,
    (analyzer, classpath): (&mut Analyzer<'a>, &mut Option<ClassSet<'a>>),
    (shared, node, started): (Shared<'_, '_>, NodeId, Instant),
) -> Decision<'a> {
    let cause = match previous {
        None => Cause::Unavailable,
        Some(_) if !sources.inferred => Cause::Roots,
        Some(mut previous) => {
            let current = classpath.insert(snapshot(analyzer, &setup.classpath, shared, node));
            let processors = !setup.processors.is_empty();
            return match previous.recompilation(current, &sources.digests, processors) {
                Ok(recompilation) => Decision::Incremental(recompilation, previous),
                Err(cause) => {
                    let analysis = verbose(started.elapsed());
                    shared.info(
                        node,
                        format_args!("Full recompilation is required because {cause}. Analysis took {analysis}."),
                    );
                    Decision::Full
                }
            };
        }
    };
    shared.info(node, format_args!("Full recompilation is required because {cause}."));
    Decision::Full
}

fn snapshot<'a>(analyzer: &mut Analyzer<'a>, entries: &[PathBuf], shared: Shared<'_, '_>, node: NodeId) -> ClassSet<'a> {
    let started = Instant::now();
    let snapshot = analyzer.classpath(entries);
    let elapsed = verbose(started.elapsed());
    shared.info(
        node,
        format_args!("Created classpath snapshot for incremental compilation in {elapsed}."),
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
                Root::Pattern(base, pattern) => Some(root_of(base, pattern)),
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

fn root_of(base: &Path, pattern: &FilePattern) -> PathBuf {
    let text = Path::new(pattern.as_ref());
    if pattern.is_path() {
        return base.join(text);
    }
    base.join(
        text.components()
            .take_while(|component| {
                let part = component.as_os_str().to_string_lossy();
                Pattern::escape(&part) == part
            })
            .collect::<PathBuf>(),
    )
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
