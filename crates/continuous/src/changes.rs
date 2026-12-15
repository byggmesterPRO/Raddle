use std::{
    fmt::{self, Display},
    path::PathBuf,
};

use super::config::SHOWN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    New,
    Modified,
    Deleted,
}

/// The changes that end a wait: the first few one by one, and whether there were more or watching failed.
#[derive(Debug, Default)]
pub struct Changes {
    shown: Vec<(PathBuf, Change)>,
    more: bool,
    failed: bool,
}

impl Changes {
    pub(crate) fn add(&mut self, path: PathBuf, change: Change) {
        let full = self.shown.len() == SHOWN;
        match self.shown.iter_mut().find(|(shown, _)| *shown == path) {
            Some((_, shown)) => *shown = change,
            None if full => self.more = true,
            None => self.shown.push((path, change)),
        }
    }

    pub(crate) fn failed(self) -> Self {
        Self { failed: true, ..self }
    }
}

impl Display for Changes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.shown.iter().try_for_each(|(path, change)| {
            let change = match change {
                Change::New => "new file",
                Change::Modified => "modified",
                Change::Deleted => "deleted",
            };
            writeln!(f, "{change}: {}", path.display())
        })?;
        if self.more {
            writeln!(f, "and some more changes")?;
        }
        if self.failed {
            writeln!(f, "Error when watching files - triggering a rebuild")?;
        }
        Ok(())
    }
}
