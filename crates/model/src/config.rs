pub(crate) const ENABLED_SPEC: &str = "Task is enabled";
pub(crate) const ONLY_IF_SPEC: &str = "Task satisfies onlyIf spec";
pub const SETTINGS_FILE: &str = "settings.toml";
pub const STATE_DIR: &str = ".raddle";
pub const BUILD_FILE: &str = "build.toml";
pub(crate) const INIT_FILE: &str = "init.toml";
pub(crate) const INIT_DIR: &str = "init.d";
pub(crate) const SCRIPT_EXTENSION: &str = ".toml";
pub(crate) const BUILD_SRC: &str = "buildSrc";
pub(crate) const INCLUDE_HINT: &str = "Set the 'name' or adjust the 'include' entry in settings.toml.";
pub const SEPARATOR: char = ':';
pub(crate) const PROPERTIES_FILE: &str = "gradle.properties";
pub(crate) const ENVIRONMENT_PREFIX: &str = "ORG_GRADLE_PROJECT_";
pub(crate) const SYSTEM_PREFIX: &str = "org.gradle.project.";
pub(crate) const SYSTEM_PROPERTY_PREFIX: &str = "systemProp.";
pub(crate) const PROVIDER_EXPECTED: &str = "a string, or a table with one value source and an optional `or-else`";
pub(crate) const PROVIDER_SOURCES: &str =
    "a provider takes exactly one of `gradle-property`, `system-property`, `environment-variable` or `file-contents`";
pub(crate) const DEFAULT_VERSION: &str = "unspecified";
pub(crate) const NULL: &str = "null";
pub(crate) const ELIDED: &str = "{...}";
pub(crate) const INITIAL_CAPACITY: u32 = 16;
pub(crate) const HASH_MULTIPLIER: u32 = 31;
pub(crate) const DEFAULT_STATUS: &str = "release";
pub(crate) const INTEGRATION_STATUS: &str = "integration";
pub(crate) const GROUP_SEPARATOR: char = '.';
pub(crate) const CLEAN_RULE_PREFIX: &str = "clean";
pub(crate) const CLEAN_RULE_DESCRIPTION: &str = "Pattern: clean<TaskName>: Cleans the output files of a task.";
pub(crate) const BUILD_RULE_DESCRIPTION: &str =
    "Pattern: build<ConfigurationName>: Assembles the artifacts of a configuration.";
pub(crate) const MODULE_SEPARATOR: char = ':';
pub(crate) const ARTIFACT_SEPARATOR: char = '@';
pub(crate) const DEFAULT_CONFIGURATION: &str = "default";
pub(crate) const CATALOG_FILE: &str = "gradle/libs.versions.toml";
pub(crate) const CATALOG_SEPARATORS: [char; 2] = ['_', '.'];
pub(crate) const CATALOG_SEPARATOR: char = '-';
pub(crate) const STRICT_MARKER: &str = "!!";
pub(crate) const REJECT_ALL: &str = "+";
pub(crate) const REMOTE_SCHEMES: [&str; 2] = ["http://", "https://"];
pub(crate) const MAVEN_CENTRAL_URL: &str = "https://repo.maven.apache.org/maven2/";
pub(crate) const GOOGLE_URL: &str = "https://dl.google.com/dl/android/maven2/";
pub(crate) const LOCK_FILE: &str = "gradle.lockfile";
pub(crate) const WILDCARD: &str = "*";
pub(crate) const DEFAULT_REPOSITORY_NAME: &str = "maven";
pub(crate) const MAVEN_LOCAL_NAME: &str = "MavenLocal";
pub(crate) const MAVEN_CENTRAL_NAME: &str = "MavenRepo";
pub(crate) const GOOGLE_NAME: &str = "Google";
pub(crate) const FLAT_DIR_NAME: &str = "flatDir";
pub(crate) const IVY_REPOSITORY_NAME: &str = "ivy";
pub(crate) const GRADLE_ARTIFACT_PATTERN: &str =
    "[organisation]/[module]/[revision]/[artifact]-[revision](-[classifier])(.[ext])";
pub(crate) const GRADLE_IVY_PATTERN: &str = "[organisation]/[module]/[revision]/ivy-[revision].xml";
pub(crate) const IVY_ARTIFACT_PATTERN: &str = "[organisation]/[module]/[revision]/[type]s/[artifact](.[ext])";
pub(crate) const JVM_VERSION_ATTRIBUTE: &str = "org.gradle.jvm.version";
pub(crate) const JVM_PRECEDENCE: [&str; 6] = [
    "org.gradle.category",
    "org.gradle.usage",
    JVM_VERSION_ATTRIBUTE,
    "org.gradle.libraryelements",
    "org.gradle.dependency.bundling",
    "org.gradle.jvm.environment",
];
pub(crate) const VERIFICATION_PROPERTY: &str = "org.gradle.dependency.verification";
pub(crate) const LIBS_DIRECTORY: &str = "build/libs";
pub(crate) const JAR_EXTENSION: &str = "jar";
pub(crate) const WAR_EXTENSION: &str = "war";
pub(crate) const EAR_EXTENSION: &str = "ear";
pub(crate) const JAR_EXTENSIONS: [&str; 3] = [JAR_EXTENSION, WAR_EXTENSION, EAR_EXTENSION];
pub(crate) const WEB_INF_DIRECTORY: &str = "WEB-INF";
pub(crate) const WEB_XML: &str = "web.xml";
pub(crate) const WEB_APP_DIRECTORY: &str = "src/main/webapp";
pub(crate) const PROVIDED_RUNTIME: &str = "providedRuntime";
pub(crate) const COMPILE_JAVA_TASK: &str = "compileJava";
pub(crate) const PROCESS_RESOURCES_TASK: &str = "processResources";
pub(crate) const EAR_TASK: &str = "ear";
pub(crate) const APP_DIRECTORY: &str = "src/main/application";
pub(crate) const DEPLOY_CONFIGURATION: &str = "deploy";
pub(crate) const EARLIB_CONFIGURATION: &str = "earlib";
pub(crate) const ARCHIVE_NAME_SEPARATOR: &str = "-";
pub(crate) const JAVADOC_DIRECTORY: &str = "build/docs/javadoc";
pub const RELEASE_FLAG: &str = "--release";
pub(crate) const LEGACY_JAVA_VERSION: u32 = 8;
pub(crate) const HIGHEST_JAVA_VERSION: u32 = 32;
pub(crate) const GROUP: &str = "group";
pub(crate) const VERSION: &str = "version";
pub(crate) const DESCRIPTION: &str = "description";
pub(crate) const COMPILE_CLASSPATH: &str = "compileClasspath";
pub(crate) const RUNTIME_CLASSPATH: &str = "runtimeClasspath";
pub(crate) const TEST_COMPILE_CLASSPATH: &str = "testCompileClasspath";
pub(crate) const TEST_RUNTIME_CLASSPATH: &str = "testRuntimeClasspath";
pub(crate) const JAVA_EXTENSION: &str = "java";
pub(crate) const DISTS_DIRECTORY: &str = "build/distributions";
pub(crate) const ZIP_EXTENSION: &str = "zip";
pub(crate) const TAR_EXTENSION: &str = "tar";
pub(crate) const DESTINATION_SEPARATOR: &str = "/";
pub(crate) const MAIN_DISTRIBUTION: &str = "main";
pub(crate) const DISTRIBUTION_SOURCE: &str = "src/main/dist";
pub(crate) const APPLICATION_DISTRIBUTION: &str = "src/dist";
pub(crate) const DIST_ZIP_TASK: &str = "distZip";
pub(crate) const DIST_TAR_TASK: &str = "distTar";
pub(crate) const INSTALL_TASK: &str = "installDist";
pub(crate) const INSTALL_DIRECTORY: &str = "build/install";
pub(crate) const JAR_TASK: &str = "jar";
pub(crate) const EXECUTABLE_PERMISSIONS: u32 = 0o755;
pub(crate) const BASE_EXTENSION: &str = "base";
pub(crate) const BUILD_NEEDED: &str = "buildNeeded";
pub(crate) const BUILD_DEPENDENTS: &str = "buildDependents";
pub(crate) const APPLICATION_EXTENSION: &str = "application";
pub(crate) const RUN_TASK: &str = "run";
pub(crate) const START_SCRIPTS_TASK: &str = "startScripts";
pub(crate) const EXECUTABLE_DIR: &str = "bin";
pub(crate) const INFER_MODULE_PATH: bool = true;
pub const IDENTIFIER_PATTERN: &str = r"[A-Za-z0-9_\-.]+";
pub(crate) const IDENTIFIER_CHARACTERS: &str = "_-.";
pub(crate) const JAVA_COMPONENT: &str = "java";
pub(crate) const GET: &str = "get";
pub(crate) const SET: &str = "set";
pub(crate) const COMPONENT_CONTAINER: &str =
    "SoftwareComponent container of type org.gradle.api.internal.component.DefaultSoftwareComponentContainer";
pub(crate) const MAVEN_PUBLICATION: (&str, [&str; 3]) = (
    "object of type org.gradle.api.publish.maven.internal.publication.DefaultMavenPublication",
    ["groupId", "artifactId", "version"],
);
pub(crate) const IVY_PUBLICATION: (&str, [&str; 3]) = (
    "object of type org.gradle.api.publish.ivy.internal.publication.DefaultIvyPublication",
    ["organisation", "module", "revision"],
);
pub(crate) const JAVA_VARIANTS: [&str; 4] = ["apiElements", "runtimeElements", "javadocElements", "sourcesElements"];
pub(crate) const PUBLISH_GROUP: &str = "publishing";
pub(crate) const PUBLISHING_EXTENSION: &str = "publishing";
pub(crate) const PUBLICATION_TYPES: [[&str; 2]; 2] = [
    ["(None)", "MavenPublication"],
    ["IvyPublication", "IvyPublication, MavenPublication"],
];
pub(crate) const PUBLISH_TASK: &str = "publish";
pub(crate) const PUBLISH_LOCAL_TASK: &str = "publishToMavenLocal";
pub(crate) const PUBLICATIONS_DIRECTORY: &str = "build/publications";
pub(crate) const POM_FILE: &str = "pom-default.xml";
pub(crate) const IVY_FILE: &str = "ivy.xml";
pub(crate) const MODULE_FILE: &str = "module.json";
pub(crate) const CLASSPATH_CONFIGURATION: &str = "classpath";
pub(crate) const DETACHED_CONFIGURATION: &str = "detachedConfiguration";
pub(crate) const CLASSPATH_ATTRIBUTES: [(&str, &str); 4] = [
    ("org.gradle.usage", "java-runtime"),
    ("org.gradle.category", "library"),
    ("org.gradle.libraryelements", "jar"),
    ("org.gradle.dependency.bundling", "external"),
];
pub(crate) const PLUGIN_PORTAL_URL: &str = "https://plugins.gradle.org/m2/";
pub(crate) const PLUGIN_PORTAL_NAME: &str = "Gradle Central Plugin Repository";
pub(crate) const PLUGIN_MARKER_SUFFIX: &str = ".gradle.plugin";
pub(crate) const PLUGIN_ID_SEPARATOR: char = '.';
pub(crate) const CORE_NAMESPACE: &str = "org.gradle";
pub(crate) const CORE_SOURCE: &str = "Gradle Core Plugins";
pub(crate) const NOT_CORE: &str = "not a core plugin. For more available plugins, please refer to https://docs.gradle.org/current/userguide/plugin_reference.html in the Gradle documentation.";
pub(crate) const REPOSITORIES_SOURCE: &str = "Plugin Repositories";
pub(crate) const UNVERSIONED: &str = "plugin dependency must include a version number for this source";
pub(crate) const SEARCHED: &str = "Searched in the following repositories:";
pub(crate) const CORE_VERSION: &str = "which cannot be specified with a version number. Such plugins are versioned as part of Gradle. Please remove the version number from the declaration.";
pub(crate) const CORE_ARTIFACT: &str = "which cannot be specified with a custom implementation artifact. Such plugins are versioned as part of Gradle. Please remove the custom artifact from the request.";
pub(crate) const CORE_APPLY: &str =
    "which is already on the classpath. Requesting it with the 'apply false' option is a no-op.";
pub(crate) const MODULE_FORMAT: &str =
    "The correct notation is a 3-part group:name:version notation, e.g: 'org.gradle:gradle-core:1.0'";
pub(crate) const MODULE_EMPTY: &str =
    "Group, name and version cannot be empty. Correct example: 'org.gradle:gradle-core:1.0'";
pub(crate) const NOT_FOUND: &str = "was not found in any of the following sources:";
pub(crate) const UNRESOLVED_ARTIFACT: &str = "could not resolve plugin artifact";
pub(crate) const FILE_SCHEME: &str = "file:/";
pub(crate) const URI_SEPARATOR: char = '/';
pub(crate) const PATH_SEPARATORS: [char; 2] = ['/', '\\'];
pub(crate) const UNRUNNABLE: &str = "Raddle runs no plugin implementation from the buildscript classpath, so plugin";
pub(crate) const UNKNOWN_ON_CLASSPATH: &str = "The request for this plugin could not be satisfied because the plugin is already on the classpath with an unknown version, so compatibility cannot be checked.";
pub(crate) const DIFFERENT_ON_CLASSPATH: &str = "The request for this plugin could not be satisfied because the plugin is already on the classpath with a different version";
pub(crate) const EXCLUSIVE_PLUGIN_REPOSITORIES: &str = "When using exclusive repository content in 'settings.pluginManagement.repositories', you cannot add repositories to 'buildscript.repositories'.\nFor more information, please refer to https://docs.gradle.org/current/userguide/declaring_repositories.html#declaring_content_exclusively_found_in_one_repository in the Gradle documentation.";
pub(crate) const ID_EMPTY: &str = "cannot be null or empty";
pub(crate) const ID_EDGE: &str = "cannot begin or end with '.'";
pub(crate) const ID_DOUBLE: &str = "cannot contain '..'";
pub(crate) const ID_CHARACTERS: &str = "ASCII alphanumeric characters, '.', '_' and '-'";
pub(crate) const ID_PUNCTUATION: &str = "._-";
pub(crate) const BANNED_LOG4J: (&str, &str, &str, &str) =
    ("org.apache.logging.log4j", "log4j-core", "2.17.1", "[2.0, 2.17.1)");
pub(crate) const NOT_IN_NAMESPACE: &str = "plugin is not in 'org.gradle' namespace";
pub(crate) const ID_DOUBLE_SEPARATOR: &str = "..";
pub(crate) const PLATFORM_WITH_JAVA: &str = "The \"java-platform\" plugin cannot be applied together with the \"java\" (or \"java-library\") plugin. A project is either a platform or a library but cannot be both at the same time.";
pub(crate) const JAVA_WITH_PLATFORM: &str = "The \"java\" or \"java-library\" plugin cannot be applied together with the \"java-platform\" plugin. A project is either a platform or a library but cannot be both at the same time.";
pub(crate) const PLATFORM_DEPENDENCIES: &str = "Adding dependencies to platforms is not allowed by default.\nMost likely you want to add constraints instead.\nIf you did this intentionally, you need to configure the platform extension to allow dependencies:\n    javaPlatform.allowDependencies()\nFound dependencies in the";
pub(crate) const JAVA_PLATFORM_EXTENSION: &str = "java-platform";
pub(crate) const PLATFORM_RUNTIME: &str = "runtime";
pub(crate) const SIGNING_EXTENSION: &str = "signing";
pub(crate) const UNDERSTOOD_STRUCTURES: &str =
    "Task is untracked because: Gradle doesn't understand the data structures";
pub(crate) const USER_HOME_ENV: &str = "GRADLE_USER_HOME";
pub(crate) const USER_HOME_PROPERTY: &str = "gradle.user.home";
pub(crate) const USER_HOME: &str = ".gradle";
pub(crate) const GRADLE_PLUGIN_EXTENSION: &str = "gradle-plugin";
pub(crate) const PLUGIN_DESCRIPTORS_TASK: &str = "pluginDescriptors";
pub(crate) const PLUGIN_MAVEN_PUBLICATION: &str = "pluginMaven";
pub(crate) const PLUGIN_MARKER_MAVEN: &str = "PluginMarkerMaven";
pub(crate) const DECORATED_IVY_PUBLICATION: &str =
    "org.gradle.api.publish.ivy.internal.publication.DefaultIvyPublication_Decorated";
pub(crate) const MAVEN_PUBLICATION_TYPE: &str = "org.gradle.api.publish.maven.MavenPublication";
