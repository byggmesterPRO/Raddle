use std::time::Duration;

pub(crate) const COMPILER_DIRECTORY: &str = "raddle-java-compiler";
pub(crate) const SERVER_MAIN: &str = "CompilerServer";
pub(crate) const SERVER_SOURCE: &str = "CompilerServer.java";
pub(crate) const PLUGIN_SOURCE: &str = "ConstantsPlugin.java";
/// Where javac looks up its plugins, and the one it finds there.
pub(crate) const PLUGIN_SERVICE: (&str, &[u8]) = ("META-INF/services/com.sun.source.util.Plugin", b"ConstantsPlugin\n");
/// The first JDK whose javac starts plugins by itself; before it, constants stay unrecorded.
pub(crate) const PLUGIN_VERSION: u32 = 10;
pub(crate) const CLASSES_DIRECTORY: &str = "classes";
pub(crate) const PRIMED_DIRECTORY: &str = "primed";
pub(crate) const SERVER_JAR: &str = "CompilerServer.jar";
pub(crate) const SERVER_CLASSES: &str = "CompilerServer.classlist";
pub(crate) const SERVER_ARCHIVE: &str = "CompilerServer.jsa";
pub(crate) const REGISTRY: &str = "CompilerServer.registry";
pub(crate) const STARTING_LOCK: &str = "CompilerServer.lock";
pub(crate) const TEMPORARY_SUFFIX: &str = ".tmp";
/// What a server registers when its JDK has no compiler.
pub(crate) const UNAVAILABLE: &str = "unavailable";
pub(crate) const PRIME: &str = "prime";
pub(crate) const ATTACHED: &str = "attached";
pub(crate) const SHARING_VERSION: u32 = 11;
pub(crate) const LOGGING_OFF: &str = "-Xlog:disable";
pub(crate) const RECORD_CLASSES: &str = "-XX:DumpLoadedClassList=";
pub(crate) const CLASS_LIST_INPUT: &str = "-XX:SharedClassListFile=";
pub(crate) const SHARED_ARCHIVE: &str = "-XX:SharedArchiveFile=";
pub(crate) const DUMP_ARCHIVE: &str = "-Xshare:dump";
pub(crate) const SERVER_FLAGS: &[&str] = &[
    "-XX:+UseSerialGC",
    "-XX:MinHeapFreeRatio=10",
    "-XX:MaxHeapFreeRatio=30",
    "-XX:+DisplayVMOutputToStderr",
];
pub(crate) const LAUNCH_FLAGS: &[&str] = &["-J-XX:+UseSerialGC", "-J-XX:TieredStopAtLevel=1"];
pub(crate) const CLASSPATH_FLAG: &str = "-cp";
pub(crate) const DESTINATION_FLAG: &str = "-d";
pub(crate) const ARGUMENTS_FILE_PREFIX: &str = "@";
pub(crate) const LINE_END: &[u8] = b"\n";
pub(crate) const GREETING: u32 = 0x5261_6464;
pub(crate) const MAX_REPLY: u32 = 256 << 20;
/// The length the server sends in place of the uses of constants when it recorded none.
pub(crate) const UNRECORDED: u32 = u32::MAX;
/// The server's 16 random bytes, in hex.
pub(crate) const TOKEN_LENGTH: usize = 32;
/// Gradle's daemon idle timeout, which also ends its compiler workers.
pub(crate) const IDLE_MILLIS: &str = "10800000";
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const START_TIMEOUT: Duration = Duration::from_secs(10);
pub(crate) const START_POLL: Duration = Duration::from_millis(10);
/// The environment the server's JVM and javac read once, so builds that differ in it get their own server.
pub(crate) const SERVER_ENVIRONMENT: &[&str] = &[
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
];
#[cfg(windows)]
pub(crate) const POWERSHELL: &str = r"System32\WindowsPowerShell\v1.0\powershell.exe";
#[cfg(windows)]
pub(crate) const SYSTEM_ROOT: &str = "SystemRoot";
#[cfg(windows)]
pub(crate) const START_PROCESS: [&str; 4] = [
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    "Start-Process -WindowStyle Hidden -FilePath $env:RADDLE_JAVA -WorkingDirectory $env:RADDLE_DIRECTORY -ArgumentList $env:RADDLE_ARGUMENTS",
];
#[cfg(windows)]
pub(crate) const START_VARIABLES: [&str; 3] = ["RADDLE_JAVA", "RADDLE_DIRECTORY", "RADDLE_ARGUMENTS"];
#[cfg(windows)]
pub(crate) const ARGUMENT_QUOTE: &str = "\"";
#[cfg(windows)]
pub(crate) const ARGUMENT_SEPARATOR: &str = " ";
