pub(crate) const FROM_ENV_PROPERTY: &str = "org.gradle.java.installations.fromEnv";
pub(crate) const PATHS_PROPERTY: &str = "org.gradle.java.installations.paths";
pub(crate) const AUTO_DETECT_PROPERTY: &str = "org.gradle.java.installations.auto-detect";
pub(crate) const AUTO_DOWNLOAD_PROPERTY: &str = "org.gradle.java.installations.auto-download";
pub(crate) const IDEA_JDKS_PROPERTY: &str = "org.gradle.java.installations.idea-jdks-directory";
pub(crate) const LIST_SEPARATOR: char = ',';
pub(crate) const TRUE: &str = "true";
pub(crate) const JAVA_HOME: &str = "JAVA_HOME";
pub(crate) const PATH_VARIABLE: &str = "PATH";
pub(crate) const ASDF_VARIABLE: &str = "ASDF_DATA_DIR";
pub(crate) const ASDF_DIRECTORY: &str = ".asdf";
pub(crate) const ASDF_JAVA: &str = "installs/java";
pub(crate) const SDKMAN_VARIABLE: &str = "SDKMAN_CANDIDATES_DIR";
pub(crate) const SDKMAN_DIRECTORY: &str = ".sdkman/candidates";
pub(crate) const SDKMAN_JAVA: &str = "java";
pub(crate) const JABBA_VARIABLE: &str = "JABBA_HOME";
pub(crate) const JABBA_JAVA: &str = "jdk";
pub(crate) const INTELLIJ_DIRECTORY: &str = if cfg!(target_os = "macos") {
    "Library/Java/JavaVirtualMachines"
} else {
    ".jdks"
};
pub(crate) const PROVISIONED_DIRECTORY: &str = "jdks";
pub(crate) const PROVISIONED_MARKER: &str = ".ready";
pub(crate) const MAC_HOME: &str = "Contents/Home";
pub(crate) const LINUX_ROOTS: [&str; 5] = ["/usr/lib/jvm", "/usr/lib64/jvm", "/usr/java", "/usr/local/java", "/opt/java"];
pub(crate) const JAVA_HOME_COMMAND: &str = "/usr/libexec/java_home";
pub(crate) const JAVA_HOME_ARGUMENTS: [&str; 1] = ["-V"];
pub(crate) const JAVA_VERSION_VARIABLE: &str = "JAVA_VERSION";
pub(crate) const REGISTRY_COMMAND: &str = "reg";
pub(crate) const REGISTRY_QUERY: &str = "query";
pub(crate) const REGISTRY_FLAGS: [&str; 2] = ["/s", "/v"];
pub(crate) const REGISTRY_ROOT: &str = "HKEY_LOCAL_MACHINE\\";
pub(crate) const REGISTRY_KEY_SEPARATOR: char = '\\';
pub(crate) const REGISTRY_VALUE_TYPE: &str = "REG_SZ";
pub(crate) const REGISTRY_KEYS: [(&str, &str, &str); 8] = [
    ("SOFTWARE\\AdoptOpenJDK\\JDK", "\\hotspot\\MSI", "Path"),
    ("SOFTWARE\\Eclipse Adoptium\\JDK", "\\hotspot\\MSI", "Path"),
    ("SOFTWARE\\Eclipse Foundation\\JDK", "\\hotspot\\MSI", "Path"),
    ("SOFTWARE\\JavaSoft\\JDK", "", "JavaHome"),
    ("SOFTWARE\\JavaSoft\\Java Development Kit", "", "JavaHome"),
    ("SOFTWARE\\JavaSoft\\Java Runtime Environment", "", "JavaHome"),
    ("SOFTWARE\\Wow6432Node\\JavaSoft\\Java Development Kit", "", "JavaHome"),
    ("SOFTWARE\\Wow6432Node\\JavaSoft\\Java Runtime Environment", "", "JavaHome"),
];
pub(crate) const BINARIES: &str = "bin";
pub(crate) const JAR_TOOL: &str = "jar";
pub(crate) const NATIVE_IMAGE_TOOL: &str = "native-image";
pub(crate) const EMBEDDED_JRE: &str = "jre";
pub(crate) const WINDOWS_SCRIPT: &str = "cmd";
pub(crate) const RELEASE_FILE: &str = "release";
pub(crate) const RELEASE_SEPARATOR: char = '=';
pub(crate) const RELEASE_QUOTE: char = '"';
pub(crate) const JAVA_VERSION_KEY: &str = "JAVA_VERSION";
pub(crate) const IMPLEMENTOR_KEY: &str = "IMPLEMENTOR";
pub(crate) const JVM_VARIANT_KEY: &str = "JVM_VARIANT";
pub(crate) const J9_VARIANT: &str = "j9";
pub(crate) const LEGACY_LANGUAGE_VERSION: u32 = 4;
pub(crate) const UNSPECIFIED: &str = "unspecified";
pub(crate) const OS_NAMES: [(&str, &str); 3] = [("windows", "Windows"), ("macos", "Mac OS X"), ("linux", "Linux")];
pub(crate) const ARCH_NAMES: [(&str, &str); 1] = [("x86_64", "amd64")];
pub(crate) const VERSION_SEPARATORS: [&[u8]; 3] = [b".", b".", b"._"];
pub(crate) const QUALIFIER_SEPARATORS: [u8; 2] = [b'.', b'-'];
