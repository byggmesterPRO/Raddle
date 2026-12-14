use std::{
    env::consts::{ARCH, OS},
    fmt, fs,
    path::{Path, PathBuf},
    process::Command,
    str,
};

use super::config::{
    AMD64_ARCH, I386_ARCH, INTELLIJ_DIRECTORY, JAVA_HOME_ARGUMENTS, JAVA_HOME_COMMAND, JAVA_VERSION_VARIABLE,
    LINUX_NAME, LINUX_ROOTS, LINUX_VERSION_FILE, MAC_HOME, MAC_INTELLIJ_DIRECTORY, MAC_NAME, MAC_VERSION_FILE,
    MAC_VERSION_KEY, NATIVE_IMAGE_TOOL, PLIST_STRING, REGISTRY_COMMAND, REGISTRY_FLAGS, REGISTRY_KEY_SEPARATOR,
    REGISTRY_KEYS, REGISTRY_QUERY, REGISTRY_ROOT, REGISTRY_VALUE_TYPE, VERSION_SEPARATOR, WINDOWS_11_BUILD,
    WINDOWS_NAMES, WINDOWS_SCRIPT, WINDOWS_SHELL, WINDOWS_VERSION_ARGUMENTS, WINDOWS_VERSION_MARKER, X86_64_ARCH,
    X86_ARCH,
};

const LINUX: bool = cfg!(target_os = "linux");
const MAC: bool = cfg!(target_os = "macos");
const WINDOWS: bool = cfg!(windows);

#[derive(Debug)]
pub(crate) struct Os {
    name: &'static str,
    version: Option<String>,
    arch: &'static str,
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)?;
        self.version
            .as_ref()
            .map_or(Ok(()), |version| write!(f, " {version}"))?;
        write!(f, " {}", self.arch)
    }
}

pub(crate) fn os() -> Os {
    let (name, version) = if WINDOWS {
        windows()
    } else if MAC {
        (MAC_NAME, mac_version())
    } else if LINUX {
        let version = fs::read_to_string(LINUX_VERSION_FILE).ok();
        (LINUX_NAME, version.map(|version| version.trim().to_owned()))
    } else {
        (OS, None)
    };
    let arch = match ARCH {
        X86_64_ARCH if !MAC => AMD64_ARCH,
        X86_ARCH if LINUX => I386_ARCH,
        arch => arch,
    };
    Os { name, version, arch }
}

pub(crate) fn homes() -> impl Iterator<Item = PathBuf> {
    let linux = LINUX_ROOTS
        .into_iter()
        .filter(|_| LINUX)
        .flat_map(|root| children(Path::new(root)));
    let mac = MAC.then(java_homes).into_iter().flatten();
    let windows = REGISTRY_KEYS.into_iter().filter(|_| WINDOWS).flat_map(registry);
    linux.chain(mac).chain(windows)
}

pub(crate) fn children(dir: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
}

pub(crate) const fn intellij_directory() -> &'static str {
    if MAC {
        MAC_INTELLIJ_DIRECTORY
    } else {
        INTELLIJ_DIRECTORY
    }
}

pub(crate) fn bundle(home: &Path) -> Option<PathBuf> {
    Some(home.join(MAC_HOME)).filter(|bundle| MAC && bundle.exists())
}

pub(crate) fn provisioned(location: PathBuf) -> PathBuf {
    if !MAC {
        return location;
    }
    bundle(&location)
        .or_else(|| children(&location).find_map(|dir| bundle(&dir)))
        .unwrap_or(location)
}

pub(crate) fn native_image_script(binaries: &Path) -> bool {
    WINDOWS && binaries.join(NATIVE_IMAGE_TOOL).with_extension(WINDOWS_SCRIPT).exists()
}

fn windows() -> (&'static str, Option<String>) {
    let output = Command::new(WINDOWS_SHELL)
        .args(WINDOWS_VERSION_ARGUMENTS)
        .output()
        .ok();
    let (marker, end) = WINDOWS_VERSION_MARKER;
    let version = output.as_ref().and_then(|output| {
        let (_, numbers) = str::from_utf8(&output.stdout).ok()?.split_once(marker)?;
        let mut numbers = numbers.trim_end().trim_end_matches(end).split(VERSION_SEPARATOR);
        Some((numbers.next()?, numbers.next()?, numbers.next()?.parse::<u32>().ok()?))
    });
    let (windows_10, windows_11) = WINDOWS_NAMES;
    version.map_or((windows_10, None), |(major, minor, build)| {
        let name = if build >= WINDOWS_11_BUILD {
            windows_11
        } else {
            windows_10
        };
        (name, Some(format!("{major}{VERSION_SEPARATOR}{minor}")))
    })
}

fn mac_version() -> Option<String> {
    let plist = fs::read_to_string(MAC_VERSION_FILE).ok()?;
    let (start, end) = PLIST_STRING;
    let (_, value) = plist.split_once(MAC_VERSION_KEY)?.1.split_once(start)?;
    value.split_once(end).map(|(version, _)| version.to_owned())
}

fn java_homes() -> Vec<PathBuf> {
    Command::new(JAVA_HOME_COMMAND)
        .args(JAVA_HOME_ARGUMENTS)
        .env_remove(JAVA_VERSION_VARIABLE)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map_or_default(|output| {
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .filter_map(listed)
                .map(PathBuf::from)
                .collect()
        })
}

fn listed(line: &str) -> Option<&str> {
    line.as_bytes()
        .windows(2)
        .enumerate()
        .rev()
        .find(|&(index, pair)| index > 0 && index + 2 < line.len() && pair[0].is_ascii_whitespace() && pair[1] == b'/')
        .map(|(index, _)| &line[index + 1..])
}

fn registry((key, suffix, value): (&str, &str, &str)) -> Vec<PathBuf> {
    let key = [REGISTRY_ROOT, key].concat();
    Command::new(REGISTRY_COMMAND)
        .arg(REGISTRY_QUERY)
        .arg(&key)
        .args(REGISTRY_FLAGS)
        .arg(value)
        .output()
        .ok()
        .map_or_default(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .scan(false, |under, line| {
                    if let Some(subkey) = stripped(line, &key) {
                        *under = subkey
                            .strip_prefix(REGISTRY_KEY_SEPARATOR)
                            .and_then(|subkey| suffixed(subkey, suffix))
                            .is_some_and(|version| !version.is_empty() && !version.contains(REGISTRY_KEY_SEPARATOR));
                        return Some(None);
                    }
                    Some(
                        stripped(line.trim_start(), value)
                            .map(str::trim_start)
                            .and_then(|data| stripped(data, REGISTRY_VALUE_TYPE))
                            .map(str::trim)
                            .filter(|&data| *under && !data.is_empty())
                            .map(PathBuf::from),
                    )
                })
                .flatten()
                .collect()
        })
}

fn stripped<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &text[prefix.len()..])
}

fn suffixed<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let split = text.len().checked_sub(suffix.len())?;
    text.get(split..)
        .filter(|tail| tail.eq_ignore_ascii_case(suffix))
        .map(|_| &text[..split])
}
