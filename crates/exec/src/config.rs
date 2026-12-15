use std::time::Duration;

pub(crate) const BUFFER: usize = 8192;
pub(crate) const HISTORY_FILE: &str = "task-history-2.bin";
pub(crate) const RECYCLED: usize = 64;
pub(crate) const MAX_OUT_OF_DATE_MESSAGES: usize = 3;
pub(crate) const CACHE_KEY_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const CACHE_RETENTION: Duration = Duration::from_hours(7 * 24);
pub(crate) const TEMPORARY_DIRECTORY: &str = "build/tmp";
pub(crate) const COMPILER_ARGUMENTS_FILE: &str = "java-compiler-args.txt";
pub(crate) const PREVIOUS_COMPILATION_DATA: &str = "previous-compilation-data.bin";
pub(crate) const RECURSIVE: &str = "**";
pub(crate) const JAVADOC_OPTIONS_FILE: &str = "javadoc.options";
pub(crate) const ARGUMENTS_FILE_PREFIX: &str = "@";
pub(crate) const JAVADOC_CLASSPATH: &str = "classpath";
pub(crate) const JAVADOC_QUIET: &str = "quiet";
pub(crate) const JAVADOC_DESTINATION: &str = "d";
pub(crate) const JAVADOC_WINDOW_TITLE: &str = "windowtitle";
pub(crate) const JAVADOC_DOC_TITLE: &str = "doctitle";
pub(crate) const JAVADOC_NO_TIMESTAMP: &str = "notimestamp";
pub(crate) const PROCESSING_VERSION: u32 = 6;
pub(crate) const LINE_SEPARATOR: &str = if cfg!(windows) { "\r\n" } else { "\n" };
pub(crate) const UNSHARED_TABLE: &str = "-XDuseUnsharedTable=true";
pub(crate) const CLASSPATH_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };
pub(crate) const PARENT_DIRECTORY: &str = "..";
pub(crate) const SCRIPT_GIT_REF: &str = "e709f5f3807c0b6382f8dc859fa7db25cd746d42";
pub(crate) const BATCH_SUFFIX: &str = ".bat";
pub(crate) const UNIX_HOME: &str = "$APP_HOME/";
pub(crate) const WINDOWS_HOME: &str = "%APP_HOME%\\";
pub(crate) const UNIX_SEPARATOR: char = '/';
pub(crate) const WINDOWS_SEPARATOR: char = '\\';
pub(crate) const UNIX_PATH_SEPARATOR: char = ':';
pub(crate) const WINDOWS_PATH_SEPARATOR: char = ';';
pub(crate) const UNIX_NEWLINE: &str = "\n";
pub(crate) const WINDOWS_NEWLINE: &str = "\r\n";
pub(crate) const TEST_ARGUMENTS_FILE: &str = "junit-platform-launcher-args.txt";
pub(crate) const TEST_REPORTS_DIRECTORY: &str = "junit-platform";
pub(crate) const QUOTED_CHARACTER: char = '#';
pub(crate) const JAR_FLAG: &str = "-jar";
pub(crate) const CLASSPATH_FLAG: &str = "-cp";
pub(crate) const MODULE_PATH_FLAG: &str = "--module-path";
pub(crate) const MODULE_FLAG: &str = "--module";
pub(crate) const MODULE_SEPARATOR: &str = "/";
pub(crate) const MODULE_VERSION_FLAG: &str = "--module-version";
pub(crate) const MODULE_SOURCE_PATH_FLAG: &str = "--module-source-path";
pub(crate) const JAVADOC_MODULE_PATH: &str = "-module-path";
pub(crate) const OPTS_SUFFIX: &str = "_OPTS";
pub(crate) const WORD_SEPARATOR: char = '_';
pub(crate) const BINDING_OPEN: &str = "{{";
pub(crate) const BINDING_CLOSE: &str = "}}";
#[cfg(unix)]
pub(crate) const EXECUTABLE_MODE: u32 = 0o555;
pub(crate) const MILLIS_PER_SECOND: f64 = 1000.0;
pub(crate) const MILLIS_PER_MINUTE: u128 = 60_000;
pub(crate) const MILLIS_PER_HOUR: u128 = 60 * MILLIS_PER_MINUTE;
pub(crate) const TICK: std::time::Duration = std::time::Duration::from_secs(1);
pub(crate) const IMPLEMENTATION_CLASS: &str = "implementation-class";
pub(crate) const IMPLEMENTATION_CLASSPATH: &str = "implementation-classpath";
pub(crate) const METADATA_FILE: &str = "plugin-under-test-metadata.properties";
pub(crate) const PROPERTIES_SUFFIX: &str = ".properties";
pub(crate) const PROPERTY_SEPARATOR: char = '=';
pub(crate) const PROPERTY_ESCAPES: [(char, &str); 9] = [
    ('\\', "\\\\"),
    ('=', "\\="),
    (':', "\\:"),
    ('#', "\\#"),
    ('!', "\\!"),
    ('\t', "\\t"),
    ('\n', "\\n"),
    ('\r', "\\r"),
    ('\x0c', "\\f"),
];
pub(crate) const PROPERTY_LEADING_SPACE: &str = "\\ ";
pub(crate) const PROPERTY_SPACE: char = ' ';
pub(crate) const PROPERTY_PRINTABLE_LAST: char = '~';
