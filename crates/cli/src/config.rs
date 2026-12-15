use std::time::Duration;

pub(crate) const END_OF_OPTIONS: &str = "--";
pub(crate) const WORKERS_HINT: &str = "must be a positive, non-zero, integer";
pub(crate) const DIVIDER: &str = "==============================================================================";
pub(crate) const CAUSE_INDENT: &str = "  ";
pub(crate) const CAUSE_PREFIX: &str = "> ";
pub(crate) const PROPERTY_SEPARATOR: char = '=';
pub(crate) const PARALLEL_PROPERTY: &str = "org.gradle.parallel";
pub(crate) const WORKERS_PROPERTY: &str = "org.gradle.workers.max";
pub(crate) const TRUE: &str = "true";
pub(crate) const CACHING_PROPERTY: &str = "org.gradle.caching";
pub(crate) const DAEMON_PROPERTY: &str = "org.gradle.daemon";
pub(crate) const CONFIGURATION_CACHE_PROPERTY: &str = "org.gradle.configuration-cache";
pub(crate) const BUILD_CACHE: &str = "caches/raddle-build-cache-1";
pub(crate) const LOG_LEVEL_PROPERTY: &str = "org.gradle.logging.level";
pub(crate) const LOG_LEVEL_HINT: &str = "must be one of quiet, warn, lifecycle, info, or debug";
pub(crate) const LOG_LEVEL_NAMES: [&str; 5] = ["debug", "info", "lifecycle", "warn", "quiet"];
pub(crate) const LEVEL_FLAGS: [&str; 4] = ["quiet", "warn", "info", "debug"];
pub(crate) const NO_COLOR: &str = "NO_COLOR";
pub(crate) const CONSOLE_PROPERTY: &str = "org.gradle.console";
pub(crate) const WARNING_MODE_PROPERTY: &str = "org.gradle.warning.mode";
pub(crate) const QUIET_PERIOD_PROPERTY: &str = "org.gradle.continuous.quietperiod";
pub(crate) const QUIET_PERIOD_HINT: &str = "must be a number of milliseconds";
pub(crate) const QUIET_PERIOD: Duration = Duration::from_millis(250);
/// What ctrl-d types where the terminal does not take it for the end of input.
pub(crate) const CANCEL_KEY: u8 = 4;
pub(crate) const EXIT_HINT: &str = if cfg!(windows) {
    " (ctrl-d then enter to exit)"
} else {
    " (ctrl-d to exit)"
};
