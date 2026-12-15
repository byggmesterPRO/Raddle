use std::{
    fs::{File, Metadata},
    io::{self, Read},
    path::Path,
};

use bumpalo::Bump;
use walkdir::WalkDir;
use zip::ZipArchive;

use super::{
    Cause, Uses,
    accumulator::Accumulator,
    class_set::ClassSet,
    config::{CLASS_EXTENSION, CLASS_SIZE_LIMIT, JAR_EXTENSION, PACKAGE_SEPARATOR},
    names::Names,
    visitor,
};

pub struct Analyzer<'a> {
    names: Names<'a>,
    scratch: Bump,
    label: String,
    failure: Option<Cause<'a>>,
}

impl<'a> Analyzer<'a> {
    #[must_use]
    pub fn new(arena: &'a Bump) -> Self {
        Self {
            names: Names::new(arena),
            scratch: Bump::new(),
            label: String::new(),
            failure: None,
        }
    }

    /// Analyzes the classes a compile wrote, telling `read` each class file's metadata and the hash of its bytes,
    /// so they need not be read again.
    pub fn output(&mut self, dir: &Path, mut read: impl FnMut(&Path, &Metadata, [u8; 32])) -> ClassSet<'a> {
        self.analyze(dir, false, &mut read)
    }

    /// Reads the uses of constants a compile recorded, one `origin ±user` a line.
    pub fn uses(&mut self, lines: &[u8]) -> Option<Uses<'a>> {
        Uses::read(&mut self.names, lines)
    }

    pub fn classpath<'p>(&mut self, entries: impl DoubleEndedIterator<Item = &'p Path>) -> ClassSet<'a> {
        entries
            .rev()
            .filter(|entry| entry.exists())
            .fold(ClassSet::default(), |merged, entry| {
                merged.shadowed_by(self.analyze(entry, true, &mut |_, _, _| {}))
            })
    }

    fn analyze(&mut self, set: &Path, abi: bool, read: &mut impl FnMut(&Path, &Metadata, [u8; 32])) -> ClassSet<'a> {
        let mut accumulator = Accumulator::default();
        let jar = set.extension().is_some_and(|extension| extension == JAR_EXTENSION);
        let visited = if jar {
            self.jar(set, &mut accumulator, abi)
        } else {
            Ok(())
        }
        .and_then(|()| {
            if set.is_dir() {
                self.directory(set, (&mut accumulator, abi), read)
            } else {
                Ok(())
            }
        });
        if visited.is_err() {
            self.failure = Some(Cause::Unanalyzable(self.names.intern(&set.to_string_lossy())));
        }
        accumulator.finish(self.failure.take())
    }

    fn jar(&mut self, jar: &Path, accumulator: &mut Accumulator<'a>, abi: bool) -> io::Result<()> {
        let mut archive = ZipArchive::new(File::open(jar)?).map_err(io::Error::other)?;
        (0..archive.len()).try_for_each(|index| {
            let entry = archive.by_index(index).map_err(io::Error::other)?;
            let name = entry.name().map_err(io::Error::other)?;
            if !entry.is_file() || !name.ends_with(CLASS_EXTENSION) {
                return Ok(());
            }
            self.label.clear();
            self.label
                .push_str(name.rsplit(PACKAGE_SEPARATOR).next().unwrap_or_default());
            drop(name);
            let size = entry.size();
            self.class(entry, size, accumulator, abi).map(drop)
        })
    }

    fn directory(
        &mut self,
        dir: &Path,
        (accumulator, abi): (&mut Accumulator<'a>, bool),
        read: &mut impl FnMut(&Path, &Metadata, [u8; 32]),
    ) -> io::Result<()> {
        WalkDir::new(dir).sort_by_file_name().into_iter().try_for_each(|entry| {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy();
            if !entry.file_type().is_file() || !name.ends_with(CLASS_EXTENSION) {
                return Ok(());
            }
            self.label.clear();
            self.label.push_str(&name);
            let file = File::open(entry.path())?;
            let metadata = file.metadata()?;
            let digest = self.class(&file, metadata.len(), accumulator, abi)?;
            read(entry.path(), &metadata, digest);
            Ok(())
        })
    }

    fn class(
        &mut self,
        mut reader: impl Read,
        size: u64,
        accumulator: &mut Accumulator<'a>,
        abi: bool,
    ) -> io::Result<[u8; 32]> {
        self.scratch.reset();
        let scratch = &self.scratch;
        let size = (size <= CLASS_SIZE_LIMIT)
            .then_some(size)
            .and_then(|size| usize::try_from(size).ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let bytes = scratch.alloc_slice_fill_copy(size, 0);
        reader.read_exact(bytes)?;
        let bytes: &[u8] = bytes;
        let digest = *blake3::hash(bytes).as_bytes();
        match visitor::analyze(bytes, scratch) {
            Some(class) => accumulator.add(&mut self.names, &class, digest, abi),
            None => self.failure = Some(Cause::Unanalyzable(self.names.intern(&self.label))),
        }
        Ok(digest)
    }
}
