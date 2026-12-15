use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{self as processes, Child, ChildStdin, Command as Process, ExitStatus, Stdio},
    thread,
    time::Instant,
};

use zip::{ZipWriter, write::SimpleFileOptions};

use super::{
    Address, Jdk, PLUGIN, Registered, SOURCE,
    config::{
        ATTACHED, CLASS_LIST_INPUT, CLASSES_DIRECTORY, CLASSPATH_FLAG, DESTINATION_FLAG, DUMP_ARCHIVE, IDLE_MILLIS,
        LOGGING_OFF, PLUGIN_SERVICE, PLUGIN_SOURCE, PLUGIN_VERSION, PRIME, PRIMED_DIRECTORY, RECORD_CLASSES, REGISTRY,
        SERVER_ARCHIVE, SERVER_CLASSES, SERVER_FLAGS, SERVER_JAR, SERVER_MAIN, SERVER_SOURCE, SHARED_ARCHIVE,
        SHARING_VERSION, START_POLL, START_TIMEOUT, TEMPORARY_SUFFIX,
    },
    flag, parsed,
};

/// Starts a server and waits for it to register where it listens. A `persistent` server outlives this build and
/// registers for later builds; one for this build alone registers in a file of its own and exits when the input
/// returned with it closes, however this build ends.
pub(super) fn started(jdk: Jdk<'_>, directory: &Path, persistent: bool) -> io::Result<(Address, Option<ChildStdin>)> {
    let jar = directory.join(SERVER_JAR);
    let sharing = jdk.major.is_some_and(|major| major >= SHARING_VERSION);
    if !jar.is_file() {
        installed(jdk, (directory, &jar), sharing)?;
    }
    let registry = if persistent {
        directory.join(REGISTRY)
    } else {
        temporary(directory, REGISTRY)
    };
    fs::remove_file(&registry).unwrap_or_else(drop);
    let archive = directory.join(SERVER_ARCHIVE);
    let mut process = Process::new(jdk.java);
    if sharing && archive.is_file() {
        process.arg(LOGGING_OFF).arg(flag((SHARED_ARCHIVE, &archive)));
    }
    process
        .args(SERVER_FLAGS)
        .arg(CLASSPATH_FLAG)
        .arg(&jar)
        .args([SERVER_MAIN, IDLE_MILLIS])
        .arg(&registry)
        .args((!persistent).then_some(ATTACHED))
        .current_dir(directory);
    let mut server = spawned(&mut process, persistent)?;
    let input = server.as_mut().and_then(|server| server.stdin.take());
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if let Ok(line) = fs::read_to_string(&registry) {
            if !persistent {
                fs::remove_file(&registry).unwrap_or_else(drop);
            }
            return match parsed(&line) {
                Some(Registered::At(address)) => Ok((address, input)),
                Some(Registered::Unavailable) | None => Err(io::ErrorKind::Unsupported.into()),
            };
        }
        let exited = server
            .as_mut()
            .is_some_and(|server| server.try_wait().is_ok_and(|status| status.is_some()));
        if exited || Instant::now() > deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        thread::sleep(START_POLL);
    }
}

/// Spawns the server. On Windows a persistent one starts through `Start-Process`, which hands it none of this
/// process's handles: a directly spawned child would hold the pipes of whoever reads this build's output open
/// for as long as it runs. Its paths reach powershell as environment variables, so nothing needs quoting.
#[cfg(windows)]
fn spawned(process: &mut Process, persistent: bool) -> io::Result<Option<Child>> {
    use std::{env, ffi::OsString};

    use super::config::{ARGUMENT_QUOTE, ARGUMENT_SEPARATOR, POWERSHELL, START_PROCESS, START_VARIABLES, SYSTEM_ROOT};
    if !persistent {
        return attached(process).map(Some);
    }
    let mut arguments = OsString::new();
    process.get_args().for_each(|argument| {
        if !arguments.is_empty() {
            arguments.push(ARGUMENT_SEPARATOR);
        }
        arguments.push(ARGUMENT_QUOTE);
        arguments.push(argument);
        arguments.push(ARGUMENT_QUOTE);
    });
    let [java, directory, list] = START_VARIABLES;
    let shell =
        env::var_os(SYSTEM_ROOT).map_or_else(|| PathBuf::from(POWERSHELL), |root| Path::new(&root).join(POWERSHELL));
    let started = quiet(
        Process::new(shell)
            .args(START_PROCESS)
            .env(java, process.get_program())
            .env(directory, process.get_current_dir().unwrap_or_else(|| Path::new(".")))
            .env(list, arguments),
    )?;
    if started.success() {
        Ok(None)
    } else {
        Err(io::ErrorKind::Other.into())
    }
}

/// Spawns the server; a persistent one in a process group of its own, so it outlives this build.
#[cfg(unix)]
fn spawned(process: &mut Process, persistent: bool) -> io::Result<Option<Child>> {
    use std::os::unix::process::CommandExt;
    if !persistent {
        return attached(process).map(Some);
    }
    process
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(Some)
}

/// A server for this build alone, reading the input whose end stops it.
fn attached(process: &mut Process) -> io::Result<Child> {
    process
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// Compiles the server and packs it into a jar, as class-data sharing takes jars but not class directories; with
/// sharing, records the classes a first compile loads and dumps them into the server's archive.
fn installed(jdk: Jdk<'_>, (directory, jar): (&Path, &Path), sharing: bool) -> io::Result<()> {
    let (source, classes) = (directory.join(SERVER_SOURCE), directory.join(CLASSES_DIRECTORY));
    let plugin = jdk
        .major
        .filter(|&major| major >= PLUGIN_VERSION)
        .map(|_| directory.join(PLUGIN_SOURCE));
    fs::create_dir_all(&classes)?;
    fs::write(&source, SOURCE)?;
    plugin.as_ref().map_or(Ok(()), |plugin| fs::write(plugin, PLUGIN))?;
    let mut compiler = Process::new(jdk.javac);
    compiler.arg(DESTINATION_FLAG).arg(&classes).arg(&source).args(&plugin);
    if !quiet(&mut compiler)?.success() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let temporary = temporary(directory, SERVER_JAR);
    let mut writer = ZipWriter::new(File::create(&temporary)?);
    fs::read_dir(&classes)?.try_for_each(|entry| {
        let entry = entry?;
        writer.start_file(entry.file_name().to_string_lossy(), SimpleFileOptions::default())?;
        writer.write_all(&fs::read(entry.path())?)
    })?;
    if plugin.is_some() {
        let (service, name) = PLUGIN_SERVICE;
        writer.start_file(service, SimpleFileOptions::default())?;
        writer.write_all(name)?;
    }
    writer.finish().map_err(io::Error::other)?;
    let (list, archive) = (directory.join(SERVER_CLASSES), directory.join(SERVER_ARCHIVE));
    fs::remove_file(&archive).unwrap_or_else(drop);
    fs::rename(&temporary, jar)?;
    if sharing {
        let mut primed = Process::new(jdk.java);
        primed
            .arg(flag((RECORD_CLASSES, &list)))
            .args(SERVER_FLAGS)
            .arg(CLASSPATH_FLAG)
            .arg(jar)
            .args([SERVER_MAIN, PRIME])
            .arg(directory.join(PRIMED_DIRECTORY))
            .arg(&source);
        if quiet(&mut primed).is_ok_and(|status| status.success()) {
            dumped(jdk.java, jar, (&list, &archive));
        }
    }
    Ok(())
}

/// Writes the class-data archive from the recorded class list, beside it first so no reader sees half of it;
/// a failed dump leaves the server unarchived.
fn dumped(java: &Path, jar: &Path, (list, archive): (&Path, &Path)) {
    let temporary = temporary(archive.parent().unwrap_or(archive), SERVER_ARCHIVE);
    let mut process = Process::new(java);
    process
        .args([LOGGING_OFF, DUMP_ARCHIVE])
        .args(SERVER_FLAGS)
        .arg(flag((CLASS_LIST_INPUT, list)))
        .arg(flag((SHARED_ARCHIVE, &temporary)))
        .arg(CLASSPATH_FLAG)
        .arg(jar);
    if quiet(&mut process).is_ok_and(|status| status.success()) {
        fs::rename(temporary, archive).unwrap_or_else(drop);
    }
}

fn temporary(directory: &Path, name: &str) -> PathBuf {
    directory.join(format!("{name}.{}{TEMPORARY_SUFFIX}", processes::id()))
}

fn quiet(process: &mut Process) -> io::Result<ExitStatus> {
    process
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
}
