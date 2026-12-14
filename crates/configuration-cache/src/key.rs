use blake3::{Hash, Hasher};
use raddle_model::{Build, Projects, SEPARATOR};

use super::{
    Request,
    config::{RUN_TASKS, VERSION},
};

pub fn key(build: &Build, request: Request<'_>) -> Hash {
    let mut hasher = Hasher::new();
    put(&mut hasher, VERSION.as_bytes());
    hasher.update(&[RUN_TASKS]);
    let relative = request.tasks.is_empty()
        || request
            .tasks
            .iter()
            .chain(request.excluded)
            .any(|name| !name.starts_with(SEPARATOR));
    if relative {
        let projects = build.projects();
        let dir = projects.dir(request.current);
        let dir = dir.strip_prefix(projects.dir(Projects::ROOT)).unwrap_or(dir);
        put(&mut hasher, dir.as_os_str().as_encoded_bytes());
    }
    [request.tasks, request.excluded].into_iter().for_each(|names| {
        count(&mut hasher, names.len());
        names.iter().for_each(|name| put(&mut hasher, name.as_bytes()));
    });
    hasher.update(&[u8::from(build.properties().network().offline)]);
    hasher.finalize()
}

pub fn put(hasher: &mut Hasher, bytes: &[u8]) {
    count(hasher, bytes.len());
    hasher.update(bytes);
}

pub fn count(hasher: &mut Hasher, count: usize) {
    hasher.update(&u64::try_from(count).unwrap_or(u64::MAX).to_le_bytes());
}
