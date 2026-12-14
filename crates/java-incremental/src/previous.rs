use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize, Serializer};

use super::{Cause, ClassSet, Digest, Recompilation, Source, recompilation};

#[derive(Serialize, Deserialize)]
struct Data<S, C> {
    configuration: Digest,
    outputs: Digest,
    sources: S,
    output: C,
    classpath: C,
}

struct Digests<'s, 'a>(&'s [Source<'a>]);

pub struct Previous<'a> {
    sources: FxHashMap<&'a str, Digest>,
    output: ClassSet<'a>,
    classpath: ClassSet<'a>,
}

impl Serialize for Digests<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|source| (source.relative, source.digest)))
    }
}

impl<'a> Previous<'a> {
    #[must_use]
    pub fn decode(bytes: &'a [u8], configuration: &Digest, outputs: &Digest) -> Option<Self> {
        let data = postcard::from_bytes::<Data<FxHashMap<&'a str, Digest>, ClassSet<'a>>>(bytes).ok()?;
        (data.configuration == *configuration && data.outputs == *outputs).then_some(Self {
            sources: data.sources,
            output: data.output,
            classpath: data.classpath,
        })
    }

    pub fn recompilation(
        &mut self,
        classpath: &ClassSet<'a>,
        sources: &[Source<'a>],
        processors: bool,
    ) -> Result<Recompilation<'a>, Cause<'a>> {
        recompilation::recompile(
            (&self.output, &self.classpath),
            &mut self.sources,
            classpath,
            sources,
            processors,
        )
    }

    pub fn store(&self, path: &Path, keys: (&Digest, &Digest), sources: &[Source<'_>]) -> io::Result<()> {
        write(path, keys, sources, &self.output, &self.classpath)
    }
}

pub fn store(
    path: &Path,
    keys: (&Digest, &Digest),
    sources: &[Source<'_>],
    output: &ClassSet<'_>,
    classpath: ClassSet<'_>,
) -> io::Result<()> {
    write(path, keys, sources, output, &classpath.reduced(output))
}

fn write(
    path: &Path,
    (configuration, outputs): (&Digest, &Digest),
    sources: &[Source<'_>],
    output: &ClassSet<'_>,
    classpath: &ClassSet<'_>,
) -> io::Result<()> {
    let data = Data {
        configuration: *configuration,
        outputs: *outputs,
        sources: Digests(sources),
        output,
        classpath,
    };
    postcard::to_io(&data, BufWriter::new(File::create(path)?))
        .map_err(io::Error::other)?
        .flush()
}
