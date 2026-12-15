use std::{ops::RangeInclusive, time::Duration};

pub(crate) const GRADLE_VERSION: &str = "10.0.0";
pub(crate) const VERSION_PATTERN: &str =
    r"^(([0-9]+)(\.[0-9]+)+)(-([A-Za-z]+)-([A-Za-z0-9_]+))?(-(SNAPSHOT|[0-9]{14}([-+][0-9]{4})?))?$";
pub(crate) const VERSION_PART: usize = 1;
pub(crate) const MAJOR_PART: usize = 2;
pub(crate) const STAGE_PART: usize = 4;
pub(crate) const STAGE_NAME_PART: usize = 5;
pub(crate) const SNAPSHOT_PART: usize = 8;
pub(crate) const VERSION_SEPARATOR: char = '.';
pub(crate) const SNAPSHOT_STAGES: [&str; 2] = ["snapshot", "commit"];
pub(crate) const SEMANTIC_MAJOR: u32 = 9;
pub(crate) const DYNAMIC_VERSIONS: [(&str, &str); 5] = [
    ("latest", "current"),
    ("release-candidate", "release-candidate"),
    ("release-milestone", "milestone"),
    ("release-nightly", "release-nightly"),
    ("nightly", "nightly"),
];
pub(crate) const SERVICES: &str = "https://services.gradle.org";
pub(crate) const VERSIONS: &str = "/versions/";
pub(crate) const RELEASES: &str = "/distributions";
pub(crate) const SNAPSHOTS: &str = "/distributions-snapshots";
pub(crate) const DISTRIBUTION_NAME: &str = "gradle";
pub(crate) const ZIP_SUFFIX: &str = ".zip";
pub(crate) const BIN: &str = "bin";
pub(crate) const ALL: &str = "all";
pub(crate) const CLASSIFIER_SEPARATOR: char = '-';
pub(crate) const URL_SUFFIXES: [char; 2] = ['?', '#'];
pub(crate) const PATH_SEPARATOR: char = '/';
pub(crate) const AUTHORITY_START: &str = "://";
pub(crate) const AUTHORITY_ENDS: [char; 3] = ['/', '?', '#'];
pub(crate) const USER_INFO_END: char = '@';
pub(crate) const AUTHORIZATION: &str = "Authorization";
pub(crate) const BASIC: &str = "Basic ";
pub(crate) const RELEASES_HINT: &str = "Specify a valid Gradle release listed on https://gradle.org/releases/.";
pub(crate) const DYNAMIC_HINT: &str = "Use one of the following dynamic version specifications: ";
pub(crate) const LIST_SEPARATOR: &str = ", ";
pub(crate) const HINT_END: &str = ".";

pub(crate) const WRAPPER_DIR: [&str; 2] = ["gradle", "wrapper"];
pub(crate) const PROPERTIES_FILE: &str = "gradle-wrapper.properties";
pub(crate) const JAR_FILE: &str = "gradle-wrapper.jar";
pub(crate) const UNIX_SCRIPT: (&str, &str) = ("gradlew", include_str!("gradlew"));
pub(crate) const BATCH_SCRIPT: (&str, &str) = ("gradlew.bat", include_str!("gradlew.bat"));
#[cfg(unix)]
pub(crate) const EXECUTABLE_MODE: u32 = 0o555;

pub(crate) const DISTRIBUTION_URL: &str = "distributionUrl";
pub(crate) const DISTRIBUTION_BASE: &str = "distributionBase";
pub(crate) const DISTRIBUTION_PATH: &str = "distributionPath";
pub(crate) const DISTRIBUTION_SHA_256_SUM: &str = "distributionSha256Sum";
pub(crate) const ZIP_STORE_BASE: &str = "zipStoreBase";
pub(crate) const ZIP_STORE_PATH: &str = "zipStorePath";
pub(crate) const NETWORK_TIMEOUT: &str = "networkTimeout";
pub(crate) const VALIDATE_DISTRIBUTION_URL: &str = "validateDistributionUrl";
pub(crate) const RETRIES: &str = "retries";
pub(crate) const RETRY_BACK_OFF: &str = "retryBackOffMs";

pub(crate) const PATH_BASES: [&str; 2] = ["PROJECT", "GRADLE_USER_HOME"];
pub(crate) const DEFAULT_BASE: &str = "GRADLE_USER_HOME";
pub(crate) const DEFAULT_PATH: &str = "wrapper/dists";
pub(crate) const DEFAULT_NETWORK_TIMEOUT: i32 = 10000;
pub(crate) const DEFAULT_RETRIES: i32 = 0;
pub(crate) const DEFAULT_RETRY_BACK_OFF: i32 = 500;
pub(crate) const DEFAULT_VALIDATE: bool = true;
pub(crate) const BOOLEANS: [(&str, bool); 2] = [("true", true), ("false", false)];
pub(crate) const FILE_SCHEME: &str = "file";
pub(crate) const HTTP_SCHEME: &str = "http";
pub(crate) const HIDDEN_USER: &str = "***@";
pub(crate) const HEAD_OK: u16 = 200;
pub(crate) const NETWORK_TIMEOUT_LIMIT: Duration = Duration::from_secs(10);
pub(crate) const ESCAPES: [(char, &str); 9] = [
    ('\\', "\\\\"),
    ('\t', "\\t"),
    ('\n', "\\n"),
    ('\r', "\\r"),
    ('\u{c}', "\\f"),
    ('=', "\\="),
    (':', "\\:"),
    ('#', "\\#"),
    ('!', "\\!"),
];
pub(crate) const LEADING_SPACE: (char, &str) = (' ', "\\ ");
pub(crate) const PRINTABLE: RangeInclusive<char> = ' '..='~';
pub(crate) const KEY_SEPARATOR: char = '=';
pub(crate) const LINE_SEPARATOR: char = '\n';
pub(crate) const UNICODE_ESCAPE: &str = "\\u";
