use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, BufWriter, Write},
    iter,
    marker::PhantomData,
    path::{Path, PathBuf},
    process::Command as Process,
};

use raddle_deps::Session;
use raddle_model::{Build, Compile, JavaTool, Language, RELEASE_FLAG};

use super::{
    ActionError,
    config::{CLASSPATH_SEPARATOR, COMPILER_ARGUMENTS_FILE, PROCESSING_VERSION, UNSHARED_TABLE},
    created, entries, fingerprint, launched, toolchain,
};

pub struct Setup {
    pub javac: PathBuf,
    pub destination: PathBuf,
    pub headers: Option<PathBuf>,
    pub generated: Option<PathBuf>,
    pub classpath: Vec<PathBuf>,
    pub processors: Vec<PathBuf>,
    language: Language,
}

struct Main;
struct Classpath;
struct User;
struct Sources;

struct Arguments<W, S> {
    out: W,
    stage: PhantomData<S>,
}

struct Options<'a> {
    language: Language,
    destination: &'a Path,
    headers: Option<&'a Path>,
    generated: Option<&'a Path>,
    processors: &'a [PathBuf],
    sourcepath: bool,
}

impl<W: Write, S> Arguments<W, S> {
    fn next<T>(self) -> Arguments<W, T> {
        Arguments {
            out: self.out,
            stage: PhantomData,
        }
    }

    fn word(&mut self, word: &str) -> io::Result<()> {
        self.joined(iter::once(Cow::Borrowed(word)))
    }

    fn path(&mut self, flag: &str, path: Option<&Path>) -> io::Result<()> {
        path.map_or(Ok(()), |path| {
            self.word(flag)?;
            self.joined(iter::once(path.to_string_lossy()))
        })
    }

    fn joined<'w>(&mut self, words: impl Iterator<Item = Cow<'w, str>> + Clone) -> io::Result<()> {
        let (empty, quoted) = words.clone().fold((true, false), |(empty, quoted), word| {
            (empty && word.is_empty(), quoted || word.contains(char::is_whitespace))
        });
        if empty {
            return self.out.write_all(b"\"\"\n");
        }
        let quote: &[u8] = if quoted { b"\"" } else { b"" };
        self.out.write_all(quote)?;
        words.enumerate().try_for_each(|(index, word)| {
            if index > 0 {
                write!(self.out, "{CLASSPATH_SEPARATOR}")?;
            }
            escaped(&mut self.out, &word)
        })?;
        self.out.write_all(quote)?;
        self.out.write_all(b"\n")
    }
}

impl<W: Write> Arguments<W, Main> {
    const fn new(out: W) -> Self {
        Self {
            out,
            stage: PhantomData,
        }
    }

    fn main(mut self, options: &Options<'_>) -> io::Result<Arguments<W, Classpath>> {
        match options.language {
            Language::Release(release) => writeln!(self.out, "{RELEASE_FLAG}\n{release}")?,
            Language::Compatibility { source, target } => writeln!(self.out, "-source\n{source}\n-target\n{target}")?,
            Language::Flagged { .. } => {}
        }
        self.path("-d", Some(options.destination))?;
        self.path("-h", options.headers)?;
        self.word("-g")?;
        if options.sourcepath {
            self.word("-sourcepath")?;
            self.word("")?;
        }
        if options
            .language
            .source()
            .is_none_or(|source| source.major() >= PROCESSING_VERSION)
        {
            if options.processors.is_empty() {
                self.word("-proc:none")?;
            } else {
                self.word("-processorpath")?;
                self.joined(options.processors.iter().map(|path| path.to_string_lossy()))?;
            }
            self.path("-s", options.generated)?;
        }
        self.word(UNSHARED_TABLE)?;
        Ok(self.next())
    }
}

impl<W: Write> Arguments<W, Classpath> {
    fn classpath<'p>(mut self, classpath: impl Iterator<Item = &'p Path> + Clone) -> io::Result<Arguments<W, User>> {
        self.word("-classpath")?;
        self.joined(classpath.map(Path::to_string_lossy))?;
        Ok(self.next())
    }
}

impl<W: Write> Arguments<W, User> {
    fn user(mut self, arguments: &[String]) -> io::Result<Arguments<W, Sources>> {
        arguments.iter().try_for_each(|argument| self.word(argument))?;
        Ok(self.next())
    }
}

impl<W: Write> Arguments<W, Sources> {
    fn sources<'p>(mut self, mut sources: impl Iterator<Item = &'p Path>) -> io::Result<W> {
        sources.try_for_each(|source| self.joined(iter::once(source.to_string_lossy())))?;
        Ok(self.out)
    }
}

fn escaped(out: &mut impl Write, word: &str) -> io::Result<()> {
    word.as_bytes()
        .split_inclusive(|byte| matches!(byte, b'\\' | b'"'))
        .try_for_each(|chunk| match chunk.split_last() {
            Some((&last @ (b'\\' | b'"'), head)) => out.write_all(head).and_then(|()| out.write_all(&[b'\\', last])),
            _ => out.write_all(chunk),
        })
}

pub fn setup(context: (&Build, &Session), dir: &Path, compile: &Compile) -> Result<Setup, ActionError> {
    let toolchain = toolchain(context.0)?;
    let javac = toolchain.tool(JavaTool::Javac);
    let Some(language) = compile.language(toolchain) else {
        return Err(ActionError::ToolchainVersion { home: javac });
    };
    if let Some(reason) = compile.arguments.iter().find_map(|argument| rejected(argument, language)) {
        return Err(ActionError::CompilerArguments(reason));
    }
    let destination = created(dir.join(compile.destination.as_ref()))?;
    let [generated, headers] = [&compile.generated, &compile.headers].map(|directory| {
        directory
            .as_ref()
            .map(|directory| created(dir.join(directory)))
            .transpose()
    });
    Ok(Setup {
        javac,
        destination,
        headers: headers?,
        generated: generated?,
        classpath: entries(fingerprint::roots(context, dir, &compile.classpath)?)?,
        processors: entries(fingerprint::roots(context, dir, &compile.processors)?)?,
        language,
    })
}

pub fn command<'p>(
    setup: &'p Setup,
    temporary: &Path,
    arguments: &[String],
    sources: impl Iterator<Item = &'p Path>,
    incremental: bool,
) -> Result<Process, ActionError> {
    let options = Options {
        language: setup.language,
        destination: &setup.destination,
        headers: setup.headers.as_deref(),
        generated: setup.generated.as_deref(),
        processors: &setup.processors,
        sourcepath: !arguments.iter().any(|argument| argument == "--module-source-path"),
    };
    let classpath = iter::once(setup.destination.as_path())
        .filter(move |_| incremental)
        .chain(setup.classpath.iter().map(PathBuf::as_path));
    let file = temporary.join(COMPILER_ARGUMENTS_FILE);
    let written = fs::create_dir_all(temporary)
        .and_then(|()| File::create(&file))
        .and_then(|out| {
            Arguments::new(BufWriter::new(out))
                .main(&options)?
                .classpath(classpath)?
                .user(arguments)?
                .sources(sources)?
                .flush()
        });
    if let Err(source) = written {
        return Err(ActionError::ArgumentsFile { path: file, source });
    }
    Ok(launched(&setup.javac, &file))
}

fn rejected(argument: &str, language: Language) -> Option<&'static str> {
    match argument.as_bytes() {
        b"-sourcepath" | b"--source-path" => Some(
            "Cannot specify -sourcepath or --source-path via `CompileOptions.compilerArgs`. Use the `CompileOptions.sourcepath` property instead.",
        ),
        b"-processorpath" | b"--processor-path" => Some(
            "Cannot specify -processorpath or --processor-path via `CompileOptions.compilerArgs`. Use the `CompileOptions.annotationProcessorPath` property instead.",
        ),
        [b'-', b'J', ..] => Some(
            "Cannot specify -J flags via `CompileOptions.compilerArgs`. Use the `CompileOptions.forkOptions.jvmArgs` property instead.",
        ),
        _ if matches!(language, Language::Release(_)) && argument == RELEASE_FLAG => {
            Some("Cannot specify --release via `CompileOptions.compilerArgs` when using `CompileOptions.release`.")
        }
        _ => None,
    }
}
