use std::{path::PathBuf, process::Command};

use super::config::{
    JAVA_HOME_ARGUMENTS, JAVA_HOME_COMMAND, JAVA_VERSION_VARIABLE, REGISTRY_COMMAND, REGISTRY_FLAGS,
    REGISTRY_KEY_SEPARATOR, REGISTRY_KEYS, REGISTRY_QUERY, REGISTRY_ROOT, REGISTRY_VALUE_TYPE,
};

pub(crate) fn homes() -> impl Iterator<Item = PathBuf> {
    let mac = cfg!(target_os = "macos").then(java_homes).into_iter().flatten();
    let windows = REGISTRY_KEYS
        .into_iter()
        .filter(|_| cfg!(windows))
        .flat_map(registry);
    mac.chain(windows)
}

fn java_homes() -> Vec<PathBuf> {
    Command::new(JAVA_HOME_COMMAND)
        .args(JAVA_HOME_ARGUMENTS)
        .env_remove(JAVA_VERSION_VARIABLE)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .filter_map(listed)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

fn listed(line: &str) -> Option<&str> {
    line.as_bytes()
        .windows(2)
        .enumerate()
        .rev()
        .find(|&(index, pair)| {
            index > 0 && index + 2 < line.len() && pair[0].is_ascii_whitespace() && pair[1] == b'/'
        })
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
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .scan(false, |under, line| {
                    if let Some(subkey) = line.strip_prefix(key.as_str()) {
                        *under = subkey
                            .strip_prefix(REGISTRY_KEY_SEPARATOR)
                            .and_then(|subkey| subkey.strip_suffix(suffix))
                            .is_some_and(|version| {
                                !version.is_empty() && !version.contains(REGISTRY_KEY_SEPARATOR)
                            });
                        return Some(None);
                    }
                    Some(
                        line.trim_start()
                            .strip_prefix(value)
                            .map(str::trim_start)
                            .and_then(|data| data.strip_prefix(REGISTRY_VALUE_TYPE))
                            .map(str::trim)
                            .filter(|&data| *under && !data.is_empty())
                            .map(PathBuf::from),
                    )
                })
                .flatten()
                .collect()
        })
        .unwrap_or_default()
}
