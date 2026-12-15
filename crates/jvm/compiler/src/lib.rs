mod config;

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{self as processes, Child, ChildStdin, ChildStdout, Command as Process, ExitStatus, Stdio},
    time::UNIX_EPOCH,
};

use parking_lot::Mutex;
use wait_timeout::ChildExt;
use zip::{ZipWriter, write::SimpleFileOptions};

use config::{
    ARGUMENTS_FILE_PREFIX, CLASS_LIST_INPUT, CLASSPATH_FLAG, COMPILER_DIRECTORY, DESTINATION_FLAG, DUMP_ARCHIVE,
    DUMP_FAILED, END_OF_REQUESTS, LAUNCH_FLAGS, LOGGING_OFF, MAX_REPLY, RECORD_CLASSES, RECORDING_SUFFIX, REPLY_MAGIC,
    SERVER_ARCHIVE, SERVER_CLASS, SERVER_CLASSES, SERVER_FLAGS, SERVER_JAR, SERVER_MAIN, SERVER_SOURCE, SHARED_ARCHIVE,
    SHARING_VERSION, STOP_TIMEOUT, TEMPORARY_SUFFIX,
};

const SOURCE: &str = include_str!("CompilerServer.java");

/// The JDK a compile runs on.
#[derive(Clone, Copy)]
pub struct Jdk<'a> {
    pub java: &'a Path,
    pub javac: &'a Path,
    pub major: Option<u32>,
}

/// The compiler JVMs of one build, one per JDK, each started by the first compile that needs it,
/// and the JDKs whose server could not start or broke, which compile in one-off processes instead.
#[derive(Default)]
pub struct Compilers(Mutex<(Vec<Server>, Vec<blake3::Hash>)>);

struct Server {
    key: blake3::Hash,
    child: Child,
    requests: ChildStdin,
    replies: BufReader<ChildStdout>,
    recording: Option<(PathBuf, PathBuf)>,
}

/// A request the server has taken; only its reply can follow.
struct Pending<'s>(&'s mut BufReader<ChildStdout>);

impl Compilers {
    /// Compiles with the arguments in `file` on this JDK's server, which runs in `root`. `None` when the
    /// server is busy or unusable, so the compile runs as a one-off process.
    pub fn compile(
        &self,
        jdk: Jdk<'_>,
        (state, root, file): (&Path, &Path, &Path),
        output: impl FnOnce() -> Vec<u8>,
    ) -> Option<(i32, Vec<u8>)> {
        let request = file.to_str().filter(|request| !request.contains('\n'))?;
        let mut guard = self.0.try_lock()?;
        let (servers, failed) = &mut *guard;
        let key = keyed(jdk.java).filter(|key| !failed.contains(key))?;
        if !servers.iter().any(|server| server.key == key) {
            let Ok(server) = Server::start(jdk, (state, root), key) else {
                failed.push(key);
                return None;
            };
            servers.push(server);
        }
        let index = servers.iter().position(|server| server.key == key)?;
        let reply = servers[index]
            .request(request)
            .and_then(|pending| pending.reply(output()));
        if reply.is_err() {
            servers.swap_remove(index).abandon();
            failed.push(key);
        }
        drop(guard);
        reply.ok()
    }
}

impl Server {
    /// Starts the server, recording the classes it loads the first time and mapping them from an archive after.
    fn start(jdk: Jdk<'_>, (state, root): (&Path, &Path), key: blake3::Hash) -> io::Result<Self> {
        let directory = state.join(COMPILER_DIRECTORY).join(key.to_hex().as_str());
        let jar = directory.join(SERVER_JAR);
        if !jar.is_file() {
            packed(jdk.javac, (&directory, &jar))?;
        }
        let mut process = Process::new(jdk.java);
        let recording = if jdk.major.is_some_and(|major| major >= SHARING_VERSION) {
            shared(&mut process, jdk.java, (&directory, &jar))
        } else {
            None
        };
        let mut child = process
            .args(SERVER_FLAGS)
            .arg(CLASSPATH_FLAG)
            .arg(&jar)
            .arg(SERVER_MAIN)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(requests), Some(replies)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        Ok(Self {
            key,
            child,
            requests,
            replies: BufReader::new(replies),
            recording,
        })
    }

    /// Kills a server whose reply broke, as it may never read another request, and keeps no class list from it.
    fn abandon(mut self) {
        self.recording = None;
        self.child.kill().unwrap_or_else(drop);
    }

    fn request(&mut self, file: &str) -> io::Result<Pending<'_>> {
        writeln!(self.requests, "{file}")?;
        Ok(Pending(&mut self.replies))
    }
}

impl Pending<'_> {
    fn reply(self, mut output: Vec<u8>) -> io::Result<(i32, Vec<u8>)> {
        let mut header = [[0; 4]; 3];
        self.0.read_exact(header.as_flattened_mut())?;
        let [magic, code, length] = header.map(u32::from_be_bytes);
        if magic != REPLY_MAGIC || length > MAX_REPLY {
            return Err(io::ErrorKind::InvalidData.into());
        }
        output.resize(usize::try_from(length).unwrap_or(usize::MAX), 0);
        self.0.read_exact(&mut output)?;
        Ok((code.cast_signed(), output))
    }
}

impl Drop for Server {
    /// An empty request ends the server, which writes its loaded class list as it exits.
    fn drop(&mut self) {
        let stopped = self
            .requests
            .write_all(END_OF_REQUESTS)
            .and_then(|()| self.child.wait_timeout(STOP_TIMEOUT))
            .is_ok_and(|status| status.is_some());
        if !stopped {
            self.child
                .kill()
                .and_then(|()| self.child.wait().map(drop))
                .unwrap_or_else(drop);
        }
        if let Some((recorded, list)) = self.recording.take().filter(|_| stopped) {
            fs::rename(recorded, list).unwrap_or_else(drop);
        }
    }
}

/// A one-off `javac` launch with quick-start flags, for compiles the servers cannot take.
#[must_use]
pub fn launched(javac: &Path, file: &Path) -> Process {
    let mut process = Process::new(javac);
    process.args(LAUNCH_FLAGS).arg(flag((ARGUMENTS_FILE_PREFIX, file)));
    process
}

/// Maps the class-data archive, dumping it first from a recorded class list, or records this run's
/// classes into a list of its own, which becomes the shared list when the server stops.
fn shared(process: &mut Process, java: &Path, (directory, jar): (&Path, &Path)) -> Option<(PathBuf, PathBuf)> {
    let (list, archive) = (directory.join(SERVER_CLASSES), directory.join(SERVER_ARCHIVE));
    let failed = directory.join(DUMP_FAILED);
    if !archive.is_file() && list.is_file() && !failed.exists() && !dumped(java, jar, (&list, &archive)) {
        File::create(failed).map_or_else(drop, drop);
    }
    process.arg(LOGGING_OFF);
    if archive.is_file() {
        process.arg(flag((SHARED_ARCHIVE, &archive)));
        return None;
    }
    let recorded = directory.join(format!("{}{RECORDING_SUFFIX}", processes::id()));
    process.arg(flag((RECORD_CLASSES, &recorded)));
    Some((recorded, list))
}

fn flag((name, value): (&str, &Path)) -> OsString {
    let mut flag = OsString::from(name);
    flag.push(value);
    flag
}

/// The server for a JDK: the server's source and the JDK's `java` launcher with its size and time,
/// so a JDK replaced in place gets a fresh server and archive.
fn keyed(java: &Path) -> Option<blake3::Hash> {
    let metadata = fs::metadata(java).ok()?;
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let mut key = blake3::Hasher::new();
    key.update(SOURCE.as_bytes());
    key.update(java.as_os_str().as_encoded_bytes());
    key.update(&metadata.len().to_le_bytes());
    key.update(&modified.as_nanos().to_le_bytes());
    Some(key.finalize())
}

/// Compiles the server and packs it into a jar, as class-data sharing takes jars but not class directories.
fn packed(javac: &Path, (directory, jar): (&Path, &Path)) -> io::Result<()> {
    let source = directory.join(SERVER_SOURCE);
    fs::create_dir_all(directory)?;
    fs::write(&source, SOURCE)?;
    if !quiet(Process::new(javac).arg(DESTINATION_FLAG).arg(directory).arg(&source))?.success() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let class = fs::read(directory.join(SERVER_CLASS))?;
    let temporary = temporary(directory, SERVER_JAR);
    let mut writer = ZipWriter::new(File::create(&temporary)?);
    writer.start_file(SERVER_CLASS, SimpleFileOptions::default())?;
    writer.write_all(&class)?;
    writer.finish().map_err(io::Error::other)?;
    for stale in [SERVER_CLASSES, SERVER_ARCHIVE, DUMP_FAILED] {
        fs::remove_file(directory.join(stale)).unwrap_or_else(drop);
    }
    fs::rename(temporary, jar)
}

/// Writes the class-data archive from the recorded class list, beside it first so no reader sees half of it.
fn dumped(java: &Path, jar: &Path, (list, archive): (&Path, &Path)) -> bool {
    let temporary = temporary(archive.parent().unwrap_or(archive), SERVER_ARCHIVE);
    let mut process = Process::new(java);
    process
        .args([LOGGING_OFF, DUMP_ARCHIVE])
        .args(SERVER_FLAGS)
        .arg(flag((CLASS_LIST_INPUT, list)))
        .arg(flag((SHARED_ARCHIVE, &temporary)))
        .arg(CLASSPATH_FLAG)
        .arg(jar);
    quiet(&mut process).is_ok_and(|status| status.success()) && fs::rename(temporary, archive).is_ok()
}

fn temporary(directory: &Path, name: &str) -> PathBuf {
    directory.join(format!("{name}.{}{TEMPORARY_SUFFIX}", processes::id()))
}

fn quiet(process: &mut Process) -> io::Result<ExitStatus> {
    process.stdout(Stdio::null()).stderr(Stdio::null()).status()
}
