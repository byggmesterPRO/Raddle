pub(crate) const LAUNCHER: [&str; 7] = [
    "org.junit.platform.console.ConsoleLauncher",
    "execute",
    "--disable-banner",
    "--disable-ansi-colors",
    "--details=none",
    "--config=junit.platform.output.capture.stdout=true",
    "--config=junit.platform.output.capture.stderr=true",
];
pub(crate) const REPORTS_OPTION: &str = "--reports-dir=";
pub(crate) const METHODS_OPTION: &str = "--include-methodname=";
pub(crate) const CLASS_OPTION: &str = "--select-class=";
pub(crate) const REPORT_PREFIX: &str = "TEST-";
pub(crate) const STALE_PREFIX: &str = "TEST";
pub(crate) const XML_EXTENSION: &str = ".xml";
pub(crate) const INDEX_FILE: &str = "index.html";
pub(crate) const CLASS_EXTENSION: &str = ".class";
pub(crate) const MODULE_INFO: &str = "module-info.class";
pub(crate) const TESTCASE: &str = "testcase";
pub(crate) const STDOUT: &str = "system-out";
pub(crate) const STDERR: &str = "system-err";
pub(crate) const FAILURES: [&str; 2] = ["failure", "error"];
pub(crate) const SKIPPED: &str = "skipped";
pub(crate) const REPORT_ENTRY: &str = "Report Entry #";
pub(crate) const LINE_SEPARATOR: &str = if cfg!(windows) { "\r\n" } else { "\n" };
pub(crate) const XML_INDENT: &str = "  ";
pub(crate) const EVENT_INDENT: usize = 4;
pub(crate) const PATH_SEPARATOR: &str = " > ";
pub(crate) const CAUSE_SEPARATOR: &str = "\nCaused by: ";
pub(crate) const CAUSE_PREFIX: &str = "Caused by: ";
pub(crate) const FRAME_PREFIX: &str = "\tat ";
pub(crate) const SHARED_PREFIX: &str = "\t... ";
pub(crate) const SHARED_SUFFIX: &str = " more";
pub(crate) const NATIVE_METHOD: &str = "Native Method";
pub(crate) const UNKNOWN_SOURCE: &str = "Unknown Source";
pub(crate) const NO_FILE: &str = "null";
pub(crate) const UNKNOWN_LINE: &str = "-1";
pub(crate) const NATIVE_LINE: &str = "-2";
pub(crate) const PACKAGE_SEPARATOR: char = '.';
pub(crate) const NESTED_SEPARATOR: char = '$';
pub(crate) const MODULE_SEPARATOR: char = '/';
pub(crate) const WILDCARD: char = '*';
pub(crate) const PARAMETERS: char = '[';
pub(crate) const UNSAFE_CHARACTERS: [char; 13] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*', ' ', '\t', '\n', '\r'];
pub(crate) const SAFE_REPLACEMENT: char = '-';
pub(crate) const INCLUDE_REASON: &str = "(filter.includeTestsMatching)";
pub(crate) const COMMAND_LINE_REASON: &str = "(--tests filter)";
pub(crate) const SIMPLE_NAME: &str = r"(?:[^#]*\.)?(?=[^.#]*#)";
pub(crate) const NESTED_CLASSES: &str = r"(?:\$[^#]*)?";
pub(crate) const ANY_METHOD: &str = "#.*";
pub(crate) const CLASS_WILDCARD: &str = "[^#]*";
pub(crate) const METHOD_WILDCARD: &str = ".*";
pub(crate) const CLASS_DOT: &str = r"\.";
pub(crate) const METHOD_DOT: &str = "[.#]";
pub(crate) const REGEX_START: char = '^';
pub(crate) const REGEX_END: &str = ".*$";
pub(crate) const INCLUDED: &str = "(?=";
pub(crate) const EXCLUDED: &str = "(?!";
pub(crate) const GROUP: &str = "(?:";
pub(crate) const GROUP_END: char = ')';
pub(crate) const LOOKAHEAD_END: &str = ")$)";
pub(crate) const ALTERNATIVE: char = '|';
pub(crate) const ESCAPE: char = '\\';
pub(crate) const FAILED: &str = "FAILED";
pub(crate) const LOCATION_PREFIX: &str = " at ";
pub(crate) const DISPLAY_NAME: &str = "display-name: ";
pub(crate) const ENGINE_OPTION: &str = "--include-engine=";
pub(crate) const INCLUDE_TAG_OPTION: &str = "--include-tag=";
pub(crate) const EXCLUDE_TAG_OPTION: &str = "--exclude-tag=";
pub(crate) const VINTAGE_ENGINE: &str = "junit-vintage";
pub(crate) const TESTNG_ENGINE: &str = "testng";
pub(crate) const DOCTYPE: &str = "<!DOCTYPE html>";
pub(crate) const MARKUP_DEPTH: usize = 24;
pub(crate) const BASE_STYLE: (&str, &str) = ("css/base-style.css", include_str!("report/base-style.css"));
pub(crate) const STYLE: (&str, &str) = ("css/style.css", include_str!("report/style.css"));
pub(crate) const SCRIPT: (&str, &str) = ("js/report.js", include_str!("report/report.js"));
pub(crate) const PARENT: &str = "../";
pub(crate) const PAGE_EXTENSION: &str = ".html";
pub(crate) const ROOT_PREFIX: &str = "Gradle Test Run ";
pub(crate) const ALL_RESULTS: &str = "All Results";
pub(crate) const TITLE_PREFIX: &str = "Test results - ";
pub(crate) const GENERATOR: &str = concat!("Raddle ", env!("CARGO_PKG_VERSION"));
pub(crate) const GENERATOR_LINK: &str = "https://www.gradle.org";
pub(crate) const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
pub(crate) const URL_SAFE: &str = "-._~!$'()*,;&=@:+";
pub(crate) const SUMMARY: &str = "summary";
pub(crate) const SUCCESS_STATUS: &str = "success";
pub(crate) const SKIPPED_STATUS: &str = "skipped";
pub(crate) const FAILURES_STATUS: &str = "failures";
