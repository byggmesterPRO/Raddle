# Raddle

Groovy + Cradle => Gradle

Rust + Cradle => Raddle

A port of [Gradle](https://github.com/gradle/gradle). Build scripts are declarative TOML instead of the Groovy/Kotlin DSL. (groovy/kotlin dsl will come later as opt-in)

```toml
# settings.toml
name = "demo"
include = ["core", "app"]

# core/build.toml
[tasks.compile]
command = ["javac", "-d", "out", "src/Main.java"]
inputs = ["src/**/*.java"]
outputs = ["out"]

[tasks.clean]
command = ["rm", "-rf", "out"]
destroys = ["out"]

[tasks.build]
depends-on = ["compile"]
finalized-by = [":report"]
```

```sh
raddle build -x test --parallel --continue
```

## Crates

| crate         | gradle counterpart                                                                                   |
| ------------- | ---------------------------------------------------------------------------------------------------- |
| `model`       | settings, project tree, task container, `Path`, name validation                                      |
| `plan`        | task selection, `NameMatcher`, `DefaultExecutionPlan`, `DetermineExecutionPlanAction`                |
| `exec`        | task executer chain, up-to-date checks, worker scheduling                                            |
| `help`        | `help`, `tasks` and `projects` reports                                                               |
| `text`        | report headings and tree rendering                                                                   |
| `option`      | built-in task options and their command line parsing                                                 |
| `rows`        | compact row tables keyed by typed ids                                                                |
| `publish`     | `MavenPublishPlugin`, `IvyPublishPlugin`, poms, ivy and module metadata, publishers                  |
| `console`     | `LogLevel`, `ConsoleOutput`, `StyledTextOutput` styles, grouped task headers                         |
| `cli`         | command line, build result and failure reporting                                                     |
| `incremental` | `SelectiveCompiler`, `JavaRecompilationSpecProvider`, `ClassSetAnalysis`, `ClassDependenciesVisitor`                |
| `testing`     | fixture and snapshot helpers                                                                         |
| `testing-jvm` | `Test`, JUnit Platform launching, `TestSelectionMatcher`, `JUnitXmlResultWriter`, test event logging |

## Status

- [x] settings and projects: `include`, project paths and ordering, name validation
- [x] tasks: `depends-on`, `must-run-after`, `should-run-after`, `finalized-by`, `enabled`, command action
- [x] task selection: exact, camel case and kebab case abbreviations, project paths, default tasks, gradle error messages
- [x] execution plan: ordering, should-run-after cycle breaking, finalizers, cycle report
- [x] execution: plan-ordered workers, per-project locks, `--parallel`, `--max-workers`, `--continue`, lifecycle outcomes, finalizers after failure
- [x] incremental build: input and output fingerprints, task history, `--rerun-tasks`
- [x] cli: `-x`, `-m`, `-p`, `-q`, grouped task output, gradle failure report, build result and task statistics
- [x] finalizer groups, including members that wait for a finalized task to start
- [x] ordinal groups: `destroys` tasks ordered against producers across command line groups
- [x] built-in tasks `help`, `tasks`, `projects` with task options `--all`, `--task`, `--rerun`
- [x] live task output, grouped when tasks overlap
- [x] file hash cache keyed by length and modified time
- [x] `sources` with `NO-SOURCE` and cleanup of previous outputs, task `timeout`
- [x] properties: `gradle.properties` in the build, each project and the user home, `ORG_GRADLE_PROJECT_*`, `-Dorg.gradle.project.*`, `-P`, `-g`, the `properties` report with `--property`, `org.gradle.parallel` and `org.gradle.workers.max`
- [x] local build cache: `cacheable` tasks, `--build-cache`, `--no-build-cache`, `org.gradle.caching`, `FROM-CACHE`
- [x] task types `Exec`, `Delete`, `Copy`, `Sync`, `Zip`, `Tar` with gradle property checks, reproducible archives, child copy specs in `with` with `into` (absolute or nested), `from`, `file-permissions` and `dir-permissions` in gradle's numeric or symbolic notation, normalized parent directories and archive roots in `into`
- [x] project `group`, `version` and `description` in `build.toml`, overriding `gradle.properties`, with versioned jar names
- [x] built-in plugins applied with `plugins = [...]`, configured by task tables; the `base` plugin with `clean`, `assemble`, `check`, `build`, the `clean<TaskName>` rule and the `[base]` archive conventions for `Zip`, `Tar` and `Jar` tasks with `archive-base-name`
- [x] task outputs wired into `inputs`, `sources` and `from` with `{ outputs = "task" }`, implying `depends-on`
- [x] gradle command line parsing: unknown options before the first task, `--`, short option clusters
- [ ] plugin resolution and plugin development
- [ ] lazy properties and providers: `Property`, `Provider`, `map`, `flatMap`
- [x] init scripts: `-I`/`--init-script`, `init.toml` and the sorted `init.d/*.toml` of the user home in gradle's order, with `[allprojects]` `plugins`, `repositories` and `properties` applied before each build file, and gradle's missing script errors
- [x] dependency management: configurations with `extends-from`, `transitive`, `can-be-resolved`, `can-be-consumed`, `can-be-declared`, locked `role`s, `artifacts` and `exclude` rules inherited through `extends-from`, the `base` plugin's `default` and `archives` configurations, module, project, file and version catalog dependencies, version catalog plugins applied by `alias`, project variants selected by consumer attributes from consumable configurations with the legacy `default` fallback, rich versions with `strictly`, `require`, `prefer`, `reject` and `!!` on modules, catalog libraries, bundles and constraints, dependency constraints on modules, catalog libraries and projects, `because` reasons in insight and rejection messages, strict versions inherited by transitive dependencies and endorsed from platforms, resolution strategies with `force`, `each-dependency` rules with `use-version`, `use-target` and `because`, `component-selection` rules rejecting versions, `substitute` with variant targets (`attributes`, `capabilities`, `features`, `platform`, `enforced-platform`) and artifact selectors (`classifier`, `artifacts`) and `fail-on` version conflicts, dynamic and changing versions, unique maven snapshot versions from `maven-metadata.xml` timestamps, module replacements, virtual and published platform alignment through `belongs-to` component rules, component metadata rules with `changing`, component and variant attributes, dependency and constraint `remove`, `modify` and `add`, capability and file rules and added variants with `base` and `lenient`, component statuses from pom, ivy and module metadata with `status` and `status-scheme` rules and `latest.<status>` selection, compile, runtime, sources, javadoc and platform variants derived from pom metadata under `jvm-ecosystem`, user attribute schemas with compatibility pairs, ordered compatibility, `pick` and `prefer` disambiguation and attribute precedence, dependency verification of artifacts, poms, parent poms, module metadata and ivy descriptors against md5, sha1, sha256 and sha512 checksums in `gradle/verification-metadata.xml` with `also-trust`, trusted artifacts and `--dependency-verification strict|lenient|off`, pgp signature verification of `.asc` files with `verify-signatures`, trusted keys with `trusting` coordinates, per-artifact `pgp` keys, ignored keys, the `verification-keyring.gpg` or `.keys` keyring and `keyring-format`, and key servers, `--write-verification-metadata` with md5, sha1, sha256 and sha512, artifact transforms with `[[transforms]]` from and to attributes, `unzip` and `command` actions, the implicit `artifactType` attribute, shortest chain search, chain disambiguation and a content-addressed transform workspace, capability conflicts with `capabilities` resolution rules, requested capabilities and features on module dependencies and in module metadata, dependency attributes, consistent resolution with `resolve-consistently-with` and the java plugin's `[java] consistent-resolution`, projects conflicting with modules by `group:name` and `prefer-project-modules`, dependency locking with `gradle.lockfile`, lock modes, ignored dependencies, `--write-locks` and `--update-locks`, remote maven repositories with `maven-central` and `google` shorthands, repository `metadata-sources`, repository content filters with `include` and `exclude` groups, subgroups, modules and versions by name or regex, `only-for-configurations`, `not-for-configurations`, `only-for-attribute`, `maven-content` releases or snapshots only and `exclusive-content`, password and header credentials from the build or gradle properties, the `files-2.1` module cache, `--offline`, `--refresh-dependencies`, `cache-dynamic-versions-for` and `cache-changing-modules-for`, gradle module metadata with variants selected by consumer attributes and the `jvm-ecosystem` attribute rules, `exclude`, file maven, flat dir and `maven-local` repositories, ivy repositories with `gradle`, `maven`, `ivy` and `pattern` layouts, `m2compatible` and credentials, ivy descriptors with configurations, `extends`, visibility, publications, configuration mappings with `->`, `*`, `@`, `#`, `%`, `!`, fallbacks and conditions, `defaultconf`, `defaultconfmapping`, `confmappingoverride`, dependency and module excludes, descriptor inheritance with `extends` and `extendType`, pom metadata with parents, properties, profiles, dependency management, bom imports and relocation, latest version conflict resolution, dynamic versions and ranges, configurations as task inputs, the `dependencies` report, `dependencyInsight` with selection reasons, variants, `--single-path` and `--all-variants`
- [ ] dependency management: buildscript and plugin resolution
- [x] publishing: the `publishing` and `maven-publish` plugins, `[publishing.publications.<name>]` maven publications `from = "java"` with `group-id`, `artifact-id` and `version`, file maven and `maven-local` repositories in `[publishing] repositories`, `generatePomFileFor<Name>Publication`, `generateMetadataFileFor<Name>Publication`, `publish<Name>PublicationTo<Repo>Repository`, `publish<Name>PublicationToMavenLocal`, `publishAllPublicationsTo<Repo>Repository`, `publishToMavenLocal` and `publish`, poms with compile and runtime scopes, exclusions, classifiers, types, platform imports and constraints in `dependencyManagement` and the gradle metadata marker, `.module` files with variants, attributes, rich versions, excludes, requested capabilities and file checksums, `.md5`, `.sha1`, `.sha256` and `.sha512` files, `maven-metadata.xml` and `maven-metadata-local.xml` merged with existing versioning and timestamped remote snapshots, classified artifacts, gradle's coordinate, artifact file and duplicate artifact checks (not the comparison with the written pom)
- [x] publishing: `ivy-publish` with `[publishing.publications.<name>]` ivy publications `type = "ivy"`, `from = "java"` with `organisation`, `module` and `revision`, file ivy repositories with the `gradle`, `maven`, `ivy` and `pattern` layouts in `[publishing] repositories`, `generateDescriptorFileFor<Name>Publication`, `generateMetadataFileFor<Name>Publication` skipped for repositories without the standard layout, `publish<Name>PublicationTo<Repo>Repository`, `publishAllPublicationsTo<Repo>Repository` and `publish`, `ivy.xml` files with the `default`, `compile`, `runtime` and optional variant configurations, artifacts with their configurations and classifiers, dependencies with configuration mappings, `revConstraint`, `transitive`, artifacts and excludes, configuration excludes and the gradle metadata marker, `.sha1`, `.sha256` and `.sha512` files, and gradle's organisation, module, revision, artifact and duplicate artifact checks
- [x] `java` plugin: `main` and `test` source sets with `compileJava`, `processResources`, `classes`, `jar`, `compileTestJava`, `processTestResources`, `testClasses`, the `implementation`, `compileOnly`, `runtimeOnly`, `annotationProcessor`, classpath and `apiElements`/`runtimeElements` configurations with jvm attributes, `assemble` building the jar, task types `JavaCompile` (javac from the toolchain with gradle's arguments file, `source`, `classpath`, `destination-directory`, `options.annotation-processor-path`, `options.header-output-directory`, `options.generated-source-output-directory`, `options.compiler-args`, `options.release`), `Javadoc` (javadoc from the toolchain with gradle's options file, `source`, `classpath`, `destination-directory`, `title`) and `Jar` with its manifest and `archive-classifier`, the `java` extension with `source-compatibility`, `target-compatibility`, `with-javadoc-jar` and `with-sources-jar`, the `javadoc` task and the `org.gradle.jvm.version` attribute on classpaths and elements through `target-jvm-from`
- [x] java compilation: incremental compile with gradle's class file dependency analysis (accessible and private dependents, inlineable constants, `package-info`, `module-info` and source retention annotations), classpath snapshots, stale class and header deletion, the previous output on the classpath, and gradle's full recompilation fallbacks and `--info` messages
- [ ] java compilation: modules, cross-project `buildNeeded` and `buildDependents`
- [x] `test`: the java plugin's `test` task of type `Test` in `check`, after `jar`, running the JUnit Platform console launcher (`junit-platform-console` on the test runtime classpath) in a forked JVM, with gradle's class detection, `test-classes-dirs`, `classpath`, `java-launcher`, `reports` (`junit-xml`, `html`), `ignore-failures`, `filter` with `include-tests-matching` and `exclude-tests-matching`, the `--tests` option, per-class `TEST-*.xml` results in gradle's JUnit XML format, a summary HTML index, gradle's `FAILED` events with short exception lines, the `N tests completed, M failed` summary and gradle's failing, no-matching and no-discovered-tests failures
- [ ] `test`: JUnit 4 and TestNG, test suites, the full HTML report, test logging options, forking options and parallel forks
- [x] `application` plugin: the `[application]` extension with `main-class`, `application-name`, `application-default-jvm-args` and `executable-dir`, the `run` task of type `JavaExec` (`java` from the toolchain, with `classpath`, `main-class`, `jvm-args` and `args`) and the `startScripts` task of type `CreateStartScripts` (gradle's unix and windows start scripts with `classpath`, `main-class`, `application-name`, `executable-dir`, `default-jvm-opts` and `output-directory`)
- [x] `distribution` plugin: the `main` distribution with `distZip`, `distTar` (uncompressed, gradle's 1970-01-02 entry times and 10 KiB records), `installDist` (`Sync` into `build/install/<name>`, deleting stale files) and `assembleDist`, `src/main/dist` contents under `<name>-<version>/`, both archives in `assemble` and the `archives` configuration, and the application's distribution with `src/dist`, the jar and `runtimeClasspath` in `lib/`, the start scripts in the `executable-dir` with `rwxr-xr-x`, the application name as base name and `installDist`'s overwrite guard
- [x] java toolchains: `[java] toolchain` with `language-version`, `vendor` (gradle's known vendors or `{ matching = "..." }`), `implementation` and `native-image-capable`, the per-task `java-compiler`, `javadoc-tool` and `java-launcher` defaulting to it, the current jvm without a language version, discovery from `org.gradle.java.installations.fromEnv`, `JAVA_HOME`, `org.gradle.java.installations.paths`, the provisioned jdks in the gradle user home and, with `org.gradle.java.installations.auto-detect`, asdf-vm, IntelliJ (`org.gradle.java.installations.idea-jdks-directory`), Jabba, SDKMAN!, common Linux locations, macOS `java_home` and the Windows registry, gradle's matching on language version, vendor, implementation and capabilities and its selection order, the toolchain's language version as the `source`/`target` convention and the `org.gradle.jvm.version` attribute, and gradle's failures for unmatched, invalid and incapable toolchains
- [x] configuration cache: `--configuration-cache`, `--no-configuration-cache` and `org.gradle.configuration-cache`, entries keyed by the requested and excluded tasks, the target project and `--offline` under `.raddle/configuration-cache`, fingerprints of the init scripts, the user home, `-P`, `-Dorg.gradle.project.*`, `ORG_GRADLE_PROJECT_*`, the settings files of the main and included builds, the catalog, build and `gradle.properties` files in gradle's order, entries written under a file lock, the task graph reused on a hit, `--refresh-dependencies`, `--write-locks` and `--update-locks` forcing a store, and gradle's `Calculating task graph as ...`, `Reusing configuration cache.` and `Configuration cache entry stored.`/`reused.` messages
- [x] composite builds: `include-build` in `settings.toml` with directories or `{ path, name }` tables, build paths in task selection (`:lib:jar`) and the `projects` report, project and task references resolved within each build, automatic substitution of module dependencies by the projects of included builds with the `By composite build` reason, the producing tasks wired before the consumer, and gradle's included build errors
- [ ] daemon, file watching, continuous build
- [x] log levels `-q`, `-w`, `-i`, `-d` with the last one winning, and `org.gradle.logging.level`
- [x] console output: `--console` with `plain`, `auto`, `rich`, `verbose` and `colored` and `org.gradle.console`, task headers for every task or only for tasks with output as gradle chooses per mode, gradle's ansi styling of headers, outcomes, failures and the build result with `NO_COLOR` keeping only bold, errors on standard output when both streams are terminals, `--warning-mode` and `org.gradle.warning.mode`
- [x] info logging: settings, project loading and project evaluation messages, `Tasks to be executed` and `Tasks that were excluded`, the caching state and build cache keys, cache loads and stores, up-to-date, no-source and no-action skips and the reasons a task is not up-to-date from its input, source and output fingerprints
- [ ] rich console status bar and progress area, `--debug` messages
- [ ] wrapper and tooling api
- [x] `onlyIf` with declarative `only-if` specs on project properties and files, `because` reasons, `SKIPPED` outcomes and the `--info` skip reason
- [ ] kotlin dsl (opt-in)
- [ ] groovy dsl (opt-in)
