use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize, Serializer};

use super::{Cause, ClassSet, Digest, Recompilation, Source, Uses, recompilation};

#[derive(Serialize, Deserialize)]
struct Data<S, C, U> {
    configuration: Digest,
    outputs: Digest,
    sources: S,
    output: C,
    classpath: C,
    uses: U,
}

struct Digests<'s, 'a>(&'s [Source<'a>]);

pub struct Previous<'a> {
    sources: FxHashMap<&'a str, Digest>,
    output: ClassSet<'a>,
    classpath: ClassSet<'a>,
    uses: Option<Uses<'a>>,
}

impl Serialize for Digests<'_, '_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|source| (source.relative, source.digest)))
    }
}

impl<'a> Previous<'a> {
    pub fn decode(bytes: &'a [u8], configuration: &Digest, outputs: &Digest) -> Result<Self, Cause<'a>> {
        let data = postcard::from_bytes::<Data<FxHashMap<&'a str, Digest>, ClassSet<'a>, Option<Uses<'a>>>>(bytes)
            .map_err(|_| Cause::Missing)?;
        (data.configuration == *configuration && data.outputs == *outputs)
            .then_some(Self {
                sources: data.sources,
                output: data.output,
                classpath: data.classpath,
                uses: data.uses,
            })
            .ok_or(Cause::Unavailable)
    }

    #[must_use]
    pub fn locates(&self, sources: &[Source<'_>]) -> bool {
        self.output.locates(sources)
    }

    pub fn recompilation(
        self,
        classpath: &ClassSet<'a>,
        sources: &[Source<'a>],
        processors: bool,
    ) -> Result<Recompilation<'a>, Cause<'a>> {
        recompilation::recompile(
            (self.output, self.uses, self.classpath),
            self.sources,
            (classpath, sources),
            processors,
        )
    }
}

pub fn store<'a>(
    path: &Path,
    (configuration, outputs): (&Digest, &Digest),
    sources: &[Source<'_>],
    (output, uses): (&ClassSet<'a>, Option<&Uses<'a>>),
    classpath: ClassSet<'a>,
) -> io::Result<()> {
    let data = Data {
        configuration: *configuration,
        outputs: *outputs,
        sources: Digests(sources),
        output,
        classpath: &classpath.reduced(output, uses),
        uses,
    };
    postcard::to_io(&data, BufWriter::new(File::create(path)?))
        .map_err(io::Error::other)?
        .flush()
}
