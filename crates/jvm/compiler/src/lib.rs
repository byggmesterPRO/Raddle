mod config;
mod launch;

use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::Path,
    process::{ChildStdin, Command as Process},
    time::UNIX_EPOCH,
};

use parking_lot::Mutex;

use config::{
    ARGUMENTS_FILE_PREFIX, COMPILER_DIRECTORY, CONNECT_TIMEOUT, GREETING, LAUNCH_FLAGS, LINE_END, MAX_REPLY, REGISTRY,
    SERVER_ENVIRONMENT, STARTING_LOCK, TOKEN_LENGTH, UNAVAILABLE, UNRECORDED,
};

const SOURCE: &str = include_str!("CompilerServer.java");
const PLUGIN: &str = include_str!("ConstantsPlugin.java");

/// The JDK a compile runs on.
#[derive(Clone, Copy)]
pub struct Jdk<'a> {
    pub java: &'a Path,
    pub javac: &'a Path,
    pub major: Option<u32>,
}

/// What a compile answered: javac's exit code and output, and the uses of constants it saw, one `origin ±user` a
/// line, when the server could record them.
pub struct Reply {
    pub code: i32,
    pub output: Vec<u8>,
    pub constants: Option<Vec<u8>>,
}

/// The compiler servers this build talks to, one per JDK. Persistent servers live in `home` across builds until they
/// idle out, like gradle's daemon; the others belong to this build and stop when it ends.
pub struct Compilers<'h> {
    home: &'h Path,
    persistent: bool,
    environment: blake3::Hash,
    known: Mutex<Known>,
}

/// The servers this build reached, the JDKs that have none, and the input that keeps this build's own servers alive.
#[derive(Default)]
struct Known {
    servers: Vec<(blake3::Hash, Address)>,
    failed: Vec<blake3::Hash>,
    attached: Vec<ChildStdin>,
}

/// Where a server listens and the token it answers to.
#[derive(Clone, Copy)]
struct Address {
    port: u16,
    token: [u8; TOKEN_LENGTH],
}

/// What a registry file says.
enum Registered {
    At(Address),
    Unavailable,
}

/// A connection the server has greeted; only a compile can follow.
struct Greeted(TcpStream);

/// A connection that has sent its compile; only the reply can follow.
struct Sent(TcpStream);

impl<'h> Compilers<'h> {
    #[must_use]
    pub fn new(home: &'h Path, persistent: bool) -> Self {
        let mut environment = blake3::Hasher::new();
        SERVER_ENVIRONMENT.iter().for_each(|name| {
            environment.update(name.as_bytes());
            if let Some(value) = env::var_os(name) {
                environment.update(value.as_encoded_bytes());
            }
            environment.update(LINE_END);
        });
        Self {
            home,
            persistent,
            environment: environment.finalize(),
            known: Mutex::default(),
        }
    }

    /// Compiles with the arguments in `file` on this JDK's server, or `None` when it has no usable server,
    /// so the compile runs as a one-off process. Compiles run side by side, each on its own server thread.
    pub fn compile(&self, jdk: Jdk<'_>, file: &Path, output: impl FnOnce() -> Vec<u8>) -> Option<Reply> {
        let request = file.to_str().filter(|request| !request.contains('\n'))?;
        let key = keyed(jdk.java, self.environment)?;
        let reply = self
            .greeted(jdk, key)?
            .send(request)
            .and_then(|sent| sent.reply(output()));
        if reply.is_err() {
            self.known.lock().failed.push(key);
        }
        reply.ok()
    }

    /// Greets the server this build already used, then, under a lock other builds respect, the registered one,
    /// then a new one.
    fn greeted(&self, jdk: Jdk<'_>, key: blake3::Hash) -> Option<Greeted> {
        let mut known = self.known.lock();
        if known.failed.contains(&key) {
            return None;
        }
        let cached = known
            .servers
            .iter()
            .find(|(server, _)| *server == key)
            .map(|&(_, address)| address);
        if let Some(greeted) = cached.and_then(Greeted::new) {
            return Some(greeted);
        }
        let directory = self.home.join(COMPILER_DIRECTORY).join(key.to_hex().as_str());
        let starting = fs::create_dir_all(&directory).and_then(|()| File::create(directory.join(STARTING_LOCK)));
        let reached = starting.ok().filter(|lock| lock.lock().is_ok()).and_then(|_lock| {
            let mut start = || {
                let (address, input) = launch::started(jdk, &directory, self.persistent).ok()?;
                known.attached.extend(input);
                Greeted::new(address).map(|greeted| (address, greeted))
            };
            match registered(&directory).filter(|_| self.persistent) {
                Some(Registered::Unavailable) => None,
                Some(Registered::At(address)) => Greeted::new(address).map(|greeted| (address, greeted)).or_else(start),
                None => start(),
            }
        });
        let Some((address, greeted)) = reached else {
            known.failed.push(key);
            return None;
        };
        known.servers.retain(|(server, _)| *server != key);
        known.servers.push((key, address));
        drop(known);
        Some(greeted)
    }
}

impl Greeted {
    fn new(address: Address) -> Option<Self> {
        let socket = SocketAddr::from((Ipv4Addr::LOCALHOST, address.port));
        let mut stream = TcpStream::connect_timeout(&socket, CONNECT_TIMEOUT).ok()?;
        stream.set_nodelay(true).ok()?;
        stream.set_read_timeout(Some(CONNECT_TIMEOUT)).ok()?;
        stream
            .write_all(&address.token)
            .and_then(|()| stream.write_all(LINE_END))
            .ok()?;
        let mut greeting = [0; 4];
        stream.read_exact(&mut greeting).ok()?;
        stream.set_read_timeout(None).ok()?;
        (u32::from_be_bytes(greeting) == GREETING).then_some(Self(stream))
    }

    fn send(mut self, file: &str) -> io::Result<Sent> {
        self.0.write_all(file.as_bytes())?;
        self.0.write_all(LINE_END)?;
        Ok(Sent(self.0))
    }
}

impl Sent {
    fn reply(mut self, output: Vec<u8>) -> io::Result<Reply> {
        let mut header = [[0; 4]; 3];
        self.0.read_exact(header.as_flattened_mut())?;
        let [code, output_length, constants] = header.map(u32::from_be_bytes);
        Ok(Reply {
            code: code.cast_signed(),
            output: self.part(output_length, output)?,
            constants: (constants != UNRECORDED)
                .then(|| self.part(constants, Vec::new()))
                .transpose()?,
        })
    }

    fn part(&mut self, length: u32, mut bytes: Vec<u8>) -> io::Result<Vec<u8>> {
        if length > MAX_REPLY {
            return Err(io::ErrorKind::InvalidData.into());
        }
        bytes.resize(usize::try_from(length).unwrap_or(usize::MAX), 0);
        self.0.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

/// A one-off `javac` launch with quick-start flags, for compiles no server can take.
#[must_use]
pub fn launched(javac: &Path, file: &Path) -> Process {
    let mut process = Process::new(javac);
    process.args(LAUNCH_FLAGS).arg(flag((ARGUMENTS_FILE_PREFIX, file)));
    process
}

fn registered(directory: &Path) -> Option<Registered> {
    parsed(&fs::read_to_string(directory.join(REGISTRY)).ok()?)
}

fn parsed(line: &str) -> Option<Registered> {
    let line = line.trim_end();
    if line == UNAVAILABLE {
        return Some(Registered::Unavailable);
    }
    let (port, token) = line.split_once(' ')?;
    Some(Registered::At(Address {
        port: port.parse().ok()?,
        token: token.as_bytes().try_into().ok()?,
    }))
}

pub(crate) fn flag((name, value): (&str, &Path)) -> OsString {
    let mut flag = OsString::from(name);
    flag.push(value);
    flag
}

/// The server for a JDK: the server's sources, the JDK's `java` launcher with its size and time, so a JDK replaced in
/// place gets a fresh server and archive, and the environment the server reads.
fn keyed(java: &Path, environment: blake3::Hash) -> Option<blake3::Hash> {
    let metadata = fs::metadata(java).ok()?;
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let mut key = blake3::Hasher::new();
    key.update(SOURCE.as_bytes());
    key.update(PLUGIN.as_bytes());
    key.update(java.as_os_str().as_encoded_bytes());
    key.update(&metadata.len().to_le_bytes());
    key.update(&modified.as_nanos().to_le_bytes());
    key.update(environment.as_bytes());
    Some(key.finalize())
}
