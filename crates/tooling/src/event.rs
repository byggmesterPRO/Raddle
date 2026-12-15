use std::fmt;

use raddle_exec::Outcome;
use raddle_model::Path;

use super::config::{FAILED, SKIPPED, STARTED, SUCCESS, TASK};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressEvent<'e> {
    Start(&'e Path),
    Finish(&'e Path, Outcome),
}

impl<'e> From<(&'e Path, Option<Outcome>)> for ProgressEvent<'e> {
    fn from((task, outcome): (&'e Path, Option<Outcome>)) -> Self {
        outcome.map_or(Self::Start(task), |outcome| Self::Finish(task, outcome))
    }
}

impl fmt::Display for ProgressEvent<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Start(task) => write!(f, "{TASK} {task} {STARTED}"),
            Self::Finish(task, Outcome::Executed) => write!(f, "{TASK} {task} {SUCCESS}"),
            Self::Finish(task, Outcome::Failed) => write!(f, "{TASK} {task} {FAILED}"),
            Self::Finish(task, Outcome::Skipped | Outcome::NoSource) => write!(f, "{TASK} {task} {SKIPPED}"),
            Self::Finish(task, outcome) => write!(f, "{TASK} {task} {outcome}"),
        }
    }
}
