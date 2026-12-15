use std::{num::NonZeroUsize, path::Path, thread, time::Duration};

use clap::Args;
use miette::{Result, miette};
use raddle_exec::Options;
use raddle_model::{Properties, Scope, compare_ignoring_case};

use super::config::{
    CACHING_PROPERTY, CONFIGURATION_CACHE_PROPERTY, DAEMON_PROPERTY, PARALLEL_PROPERTY, QUIET_PERIOD,
    QUIET_PERIOD_HINT, QUIET_PERIOD_PROPERTY, TRUE, WORKERS_HINT, WORKERS_PROPERTY,
};

#[derive(Debug, Args)]
pub struct Execution {
    #[arg(long = "continue", help = "Continue task execution after a task failure.")]
    keep_going: bool,
    #[arg(long, help = "Ignore previously cached task results.")]
    rerun_tasks: bool,
    #[command(flatten)]
    parallelism: Parallelism,
    #[command(flatten)]
    caching: Caching,
    #[command(flatten)]
    daemon: Daemon,
}

#[derive(Debug, Args)]
struct Daemon {
    #[arg(
        long,
        overrides_with = "no_daemon",
        help = "Keeps the Java compiler running between builds. Starts it if not running."
    )]
    daemon: bool,
    #[arg(
        long,
        overrides_with = "daemon",
        help = "Stops the Java compiler when the build ends."
    )]
    no_daemon: bool,
}

#[derive(Debug, Args)]
struct Caching {
    #[arg(
        long,
        overrides_with = "no_build_cache",
        help = "Enables the Raddle build cache. Raddle will try to reuse outputs from previous builds."
    )]
    build_cache: bool,
    #[arg(long, overrides_with = "build_cache", help = "Disables the Raddle build cache.")]
    no_build_cache: bool,
}

#[derive(Debug, Args)]
pub struct ConfigurationCache {
    #[arg(
        long,
        overrides_with = "no_configuration_cache",
        help = "Enables the configuration cache. Raddle will try to reuse the build configuration from previous builds."
    )]
    configuration_cache: bool,
    #[arg(
        long,
        overrides_with = "configuration_cache",
        help = "Disables the configuration cache."
    )]
    no_configuration_cache: bool,
}

#[derive(Debug, Args)]
struct Parallelism {
    #[arg(
        long,
        overrides_with = "no_parallel",
        help = "Builds projects in parallel. Raddle will attempt to determine the optimal number of executor threads to use."
    )]
    parallel: bool,
    #[arg(long, overrides_with = "parallel", help = "Disables parallel project execution.")]
    no_parallel: bool,
    #[arg(
        long,
        value_name = "N",
        value_parser = workers,
        help = "Configures the maximum number of concurrent workers Raddle is allowed to use."
    )]
    max_workers: Option<NonZeroUsize>,
}

pub fn options<'c>(
    execution: &Execution,
    properties: &Properties,
    build_cache: Option<&'c Path>,
) -> Result<Options<'c>> {
    let Parallelism {
        parallel,
        no_parallel,
        max_workers,
    } = execution.parallelism;
    let Caching {
        build_cache: cache,
        no_build_cache,
    } = execution.caching;
    let parallel = enabled(parallel, no_parallel, properties, PARALLEL_PROPERTY);
    let caching = enabled(cache, no_build_cache, properties, CACHING_PROPERTY);
    let max_workers = max_workers
        .map(Ok)
        .or_else(|| {
            properties.get(Scope::Build, WORKERS_PROPERTY).map(|value| {
                value.parse().map_err(|_| {
                    miette!("Value '{value}' given for {WORKERS_PROPERTY} Gradle property is invalid ({WORKERS_HINT})")
                })
            })
        })
        .transpose()?;
    let available = max_workers
        .or_else(|| thread::available_parallelism().ok())
        .unwrap_or(NonZeroUsize::MIN);
    Ok(Options {
        workers: if parallel { available } else { NonZeroUsize::MIN },
        keep_going: execution.keep_going,
        rerun: execution.rerun_tasks,
        build_cache: build_cache.filter(|_| caching),
        daemon: execution.daemon.daemon
            || (!execution.daemon.no_daemon
                && properties
                    .get(Scope::Build, DAEMON_PROPERTY)
                    .is_none_or(|value| compare_ignoring_case(value.trim(), TRUE).is_eq())),
    })
}

/// How long nothing may change before a continuous build starts the next build.
pub fn quiet_period(properties: &Properties) -> Result<Duration> {
    properties
        .get(Scope::Build, QUIET_PERIOD_PROPERTY)
        .map_or(Ok(QUIET_PERIOD), |value| {
            value.trim().parse().map(Duration::from_millis).map_err(|_| {
                miette!(
                    "Value '{value}' given for {QUIET_PERIOD_PROPERTY} Gradle property is invalid ({QUIET_PERIOD_HINT})"
                )
            })
        })
}

pub fn configuration_cache(flags: &ConfigurationCache, properties: &Properties) -> bool {
    enabled(
        flags.configuration_cache,
        flags.no_configuration_cache,
        properties,
        CONFIGURATION_CACHE_PROPERTY,
    )
}

fn enabled(on: bool, off: bool, properties: &Properties, name: &str) -> bool {
    on || (!off
        && properties
            .get(Scope::Build, name)
            .is_some_and(|value| compare_ignoring_case(value.trim(), TRUE).is_eq()))
}

fn workers(value: &str) -> Result<NonZeroUsize, String> {
    value
        .parse()
        .map_err(|_| format!("Argument value '{value}' given for --max-workers option is invalid ({WORKERS_HINT})"))
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use raddle_model::{StartParameter, load};
    use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

    use super::{Execution, options};

    const WORKERS: &str = indoc! {r"
        --- build.toml
        --- gradle.properties
        org.gradle.workers.max=3
    "};

    #[derive(Parser)]
    struct Flags {
        #[command(flatten)]
        execution: Execution,
    }

    fn resolve(fixture: &str, flags: &[&str], system: &[&str], project: &[&str]) -> String {
        let dir = unpack(fixture).expect("fixture unpacks");
        let pairs = |names: &[&str]| names.iter().map(|&name| (name.to_owned(), "true".to_owned())).collect();
        let home = dir.path().join("home");
        let start = StartParameter::new(Some(&home), [], pairs(system), pairs(project));
        let (build, _) = load(dir.path(), start).expect("build loads");
        let Flags { execution } = Flags::parse_from(["raddle"].iter().chain(flags));
        let resolved = options(&execution, build.properties(), Some(dir.path()));
        let shown = resolved.map_or_else(
            |error| error.to_string(),
            |options| format!("workers {} cache {}", options.workers, options.build_cache.is_some()),
        );
        format!("{flags:?} -D{system:?} -P{project:?} => {shown}")
    }

    #[test]
    fn build_options_come_from_gradle_properties_and_system_properties_only() {
        let parallel = ["org.gradle.parallel"];
        let out = [
            resolve(WORKERS, &[], &[], &[]),
            resolve(WORKERS, &[], &parallel, &[]),
            resolve(WORKERS, &[], &[], &parallel),
            resolve(WORKERS, &["--no-parallel"], &parallel, &[]),
            resolve(WORKERS, &["--max-workers", "2"], &parallel, &[]),
            resolve(WORKERS, &["--parallel", "--no-parallel"], &[], &[]),
            resolve(WORKERS, &["--no-parallel", "--parallel"], &[], &[]),
            resolve(WORKERS, &["--build-cache"], &[], &[]),
            resolve(WORKERS, &[], &["org.gradle.caching"], &[]),
            resolve(WORKERS, &["--no-build-cache"], &["org.gradle.caching"], &[]),
            resolve(WORKERS, &[], &[], &["org.gradle.caching"]),
        ]
        .join("\n");
        assert_fixture_snapshot!(WORKERS, out);
    }

    #[test]
    fn invalid_worker_property_is_reported_like_gradle() {
        let fixture = indoc! {r"
            --- build.toml
            --- gradle.properties
            org.gradle.parallel= TRUE
            org.gradle.workers.max=0
        "};
        assert_fixture_snapshot!(fixture, resolve(fixture, &[], &[], &[]));
    }
}
