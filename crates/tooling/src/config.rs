use std::num::NonZeroUsize;

use raddle_exec::Options;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const PACKAGE_SEPARATOR: char = '.';
pub(crate) const ROOT_PATH: &str = ":";
pub(crate) const BUILD_DIRECTORY: &str = "build";
pub(crate) const DESCRIPTION_PROPERTY: &str = "description";
pub(crate) const JAVA_HOME_PROPERTY: &str = "org.gradle.java.home";
pub(crate) const JVM_ARGUMENTS_PROPERTY: &str = "org.gradle.jvmargs";
pub(crate) const TASK: &str = "Task";
pub(crate) const STARTED: &str = "started";
pub(crate) const SUCCESS: &str = "SUCCESS";
pub(crate) const FAILED: &str = "failed";
pub(crate) const SKIPPED: &str = "skipped";
pub(crate) const EXCLUDED: &[&str] = &[];
pub(crate) const OPTIONS: Options<'static> = Options {
    workers: NonZeroUsize::MIN,
    keep_going: false,
    rerun: false,
    build_cache: None,
    daemon: true,
};
