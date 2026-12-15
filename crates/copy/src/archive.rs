use std::{
    fs::{self, File},
    io::{self, BufWriter, Read, Seek, Write},
    path::{Path, PathBuf},
};

use tar::{Builder, EntryType, Header};
use zip::{CompressionMethod, DateTime, ZipWriter, write::SimpleFileOptions};

use super::{
    CopyError, Descriptor, Permissions, Spec,
    config::{
        ARCHIVE_DATE, ARCHIVE_DIRECTORY_MODE, ARCHIVE_FILE_MODE, DIRECTORY_FLAG, ENTRY_SEPARATOR, FILE_FLAG, MANIFEST,
        MANIFEST_DIRECTORY, MANIFEST_FILE, TAR_RECORD, TAR_TIME,
    },
    walk::{Node, visit},
};

pub fn zip<'s, E: From<CopyError>>(
    archive: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
    (manifest, descriptor): (bool, Option<&Descriptor>),
) -> Result<bool, E> {
    let (year, month, day) = ARCHIVE_DATE;
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::from_date_and_time(year, month, day, 0, 0, 0).unwrap_or_default());
    let failed = |source| CopyError::ZipCreate {
        archive: archive.to_path_buf(),
        source,
    };
    let written = created(archive).map_err(failed).map_err(E::from).and_then(|file| {
        let mut writer = ZipWriter::new(file);
        if manifest {
            writer
                .add_directory(MANIFEST_DIRECTORY, options.unix_permissions(ARCHIVE_DIRECTORY_MODE))
                .and_then(|()| writer.start_file(MANIFEST_FILE, options.unix_permissions(ARCHIVE_FILE_MODE)))
                .map_err(io::Error::other)
                .and_then(|()| writer.write_all(MANIFEST))
                .map_err(failed)?;
        }
        let (mut modules, mut described) = (Vec::new(), false);
        visit(specs, |relative, node| {
            if manifest && (named(relative, MANIFEST_DIRECTORY) || named(relative, MANIFEST_FILE)) {
                return Ok(());
            }
            if let Some(descriptor) = descriptor.filter(|_| matches!(node, Node::File(..))) {
                described |= descriptive(relative, descriptor.file_name());
                if relative.parent() == Some(Path::new("")) {
                    modules.push(relative.to_string_lossy().into_owned());
                }
            }
            let added = match node {
                Node::Directory(_, permissions) => writer
                    .add_directory_from_path(
                        relative,
                        options.unix_permissions(mode(permissions, ARCHIVE_DIRECTORY_MODE)),
                    )
                    .map_err(io::Error::other),
                Node::File(source, permissions) => writer
                    .start_file_from_path(relative, options.unix_permissions(mode(permissions, ARCHIVE_FILE_MODE)))
                    .map_err(io::Error::other)
                    .and_then(|()| File::open(source))
                    .and_then(|mut file| io::copy(&mut file, &mut writer).map(drop)),
            };
            added.map_err(|source| {
                CopyError::Zip {
                    file: node.origin(relative).to_path_buf(),
                    archive: archive.to_path_buf(),
                    source,
                }
                .into()
            })
        })?;
        if let Some(descriptor) = descriptor.filter(|_| !described) {
            writer
                .start_file_from_path(
                    Path::new(MANIFEST_DIRECTORY).join(descriptor.file_name()),
                    options.unix_permissions(ARCHIVE_FILE_MODE),
                )
                .map_err(io::Error::other)
                .and_then(|()| write!(writer, "{}", descriptor.rendered(&modules)))
                .map_err(failed)?;
        }
        writer
            .finish()
            .map_err(|error| CopyError::Io(io::Error::other(error)))?;
        Ok(true)
    });
    discarded(archive, written)
}

pub fn tar<'s, E: From<CopyError>>(
    archive: &Path,
    specs: impl IntoIterator<Item = Result<(&'s Spec, Vec<PathBuf>), E>>,
) -> Result<bool, E> {
    let failed = |source| CopyError::TarCreate {
        archive: archive.to_path_buf(),
        source,
    };
    let written = created(archive).map_err(failed).map_err(E::from).and_then(|file| {
        let mut builder = Builder::new(BufWriter::new(file));
        visit(specs, |relative, node| {
            append(&mut builder, relative, node).map_err(|source| {
                CopyError::Tar {
                    file: node.origin(relative).to_path_buf(),
                    archive: archive.to_path_buf(),
                    source,
                }
                .into()
            })
        })?;
        builder.into_inner().and_then(padded).map_err(CopyError::Io)?;
        Ok(true)
    });
    discarded(archive, written)
}

fn append(builder: &mut Builder<impl Write>, relative: &Path, node: Node<'_>) -> io::Result<()> {
    let mut header = Header::new_ustar();
    header.set_mtime(TAR_TIME);
    header.set_uid(0);
    header.set_gid(0);
    match node {
        Node::Directory(_, permissions) => {
            header.set_entry_type(EntryType::Directory);
            header.set_mode(DIRECTORY_FLAG | mode(permissions, ARCHIVE_DIRECTORY_MODE));
            header.set_size(0);
            builder.append_data(&mut header, relative.join(""), io::empty())
        }
        Node::File(source, permissions) => {
            let file = File::open(source)?;
            header.set_entry_type(EntryType::Regular);
            header.set_mode(FILE_FLAG | mode(permissions, ARCHIVE_FILE_MODE));
            header.set_size(file.metadata()?.len());
            builder.append_data(&mut header, relative, file)
        }
    }
}

fn padded(mut out: BufWriter<File>) -> io::Result<()> {
    let written = out.stream_position()?;
    let padding = (TAR_RECORD - written % TAR_RECORD) % TAR_RECORD;
    io::copy(&mut io::repeat(0).take(padding), &mut out)?;
    out.flush()
}

fn mode(permissions: Option<Permissions>, default: u32) -> u32 {
    permissions.map_or(default, Permissions::mode)
}

fn named(relative: &Path, name: &str) -> bool {
    let mut names = name.split(ENTRY_SEPARATOR);
    relative
        .iter()
        .all(|part| names.next().is_some_and(|name| part.eq_ignore_ascii_case(name)))
        && names.next().is_none()
}

fn descriptive(relative: &Path, file_name: &str) -> bool {
    relative
        .parent()
        .is_some_and(|parent| named(parent, MANIFEST_DIRECTORY))
        && relative
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(file_name))
}

fn created(archive: &Path) -> io::Result<File> {
    archive
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| File::create(archive))
}

fn discarded<T, E>(archive: &Path, written: Result<T, E>) -> Result<T, E> {
    written.inspect_err(|_| fs::remove_file(archive).unwrap_or_default())
}
