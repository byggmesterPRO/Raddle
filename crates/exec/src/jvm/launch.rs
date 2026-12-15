use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command as Process,
};

use raddle_deps::Session;
use raddle_java_modules::inferred;
use raddle_model::{Build, JavaTool, Launch, TaskId};

use super::{
    ActionError,
    config::{CLASSPATH_FLAG, CLASSPATH_SEPARATOR, JAR_FLAG, MODULE_FLAG, MODULE_PATH_FLAG, MODULE_SEPARATOR},
    entries, fingerprint, toolchain,
};

pub fn command(
    (build, session): (&Build, &Session),
    dir: &Path,
    (task, launch, main_class): (TaskId, &Launch, Option<&str>),
    args: &[String],
) -> Result<(Process, PathBuf), ActionError> {
    let java = toolchain(build, task)?.tool(JavaTool::Java);
    let classpath = entries(fingerprint::roots((build, session), dir, &launch.classpath)?)?;
    let mut process = Process::new(&java);
    process.args(&launch.jvm_args);
    if let Some(module) = &launch.main_module {
        modular(&mut process, (module.as_str(), main_class), classpath);
    } else {
        match (main_class, classpath.as_slice()) {
            (None, [jar]) => process.arg(JAR_FLAG).arg(jar),
            (None, _) => return Err(ActionError::NoMainClass),
            (Some(main_class), []) => process.arg(main_class),
            (Some(main_class), paths) => process.arg(CLASSPATH_FLAG).arg(joined(paths)).arg(main_class),
        };
    }
    process.args(args);
    Ok((process, java))
}

fn modular(process: &mut Process, (module, main_class): (&str, Option<&str>), classpath: Vec<PathBuf>) {
    let [classpath, module_path] = inferred(true, classpath);
    [(CLASSPATH_FLAG, classpath), (MODULE_PATH_FLAG, module_path)]
        .iter()
        .filter(|(_, paths)| !paths.is_empty())
        .for_each(|(flag, paths)| {
            process.arg(flag).arg(joined(paths));
        });
    process.arg(MODULE_FLAG);
    match main_class {
        Some(main_class) => process.arg([module, MODULE_SEPARATOR, main_class].concat()),
        None => process.arg(module),
    };
}

fn joined(paths: &[PathBuf]) -> OsString {
    paths.iter().fold(OsString::new(), |mut joined, path| {
        if !joined.is_empty() {
            joined.push(CLASSPATH_SEPARATOR.encode_utf8(&mut [0; 4]));
        }
        joined.push(path);
        joined
    })
}
