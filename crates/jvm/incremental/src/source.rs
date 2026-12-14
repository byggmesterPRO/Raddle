use super::Digest;

#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub(crate) relative: &'a str,
    pub(crate) digest: Digest,
}

impl<'a> Source<'a> {
    #[must_use]
    pub const fn new(relative: &'a str, digest: Digest) -> Self {
        Self { relative, digest }
    }
}
