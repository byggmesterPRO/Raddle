use std::{
    fmt,
    hash::{Hash, Hasher},
    process,
};

use serde::Deserialize;

use super::words;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Vec<String>")]
pub struct Command {
    program: String,
    args: Vec<String>,
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.program)
    }
}

impl Hash for Command {
    fn hash<H: Hasher>(&self, state: &mut H) {
        words(state, [&self.program]);
        words(state, &self.args);
    }
}

impl From<&Command> for process::Command {
    fn from(command: &Command) -> Self {
        let mut process = Self::new(&command.program);
        process.args(&command.args);
        process
    }
}

impl TryFrom<Vec<String>> for Command {
    type Error = &'static str;

    fn try_from(words: Vec<String>) -> Result<Self, Self::Error> {
        let mut words = words.into_iter();
        let program = words
            .next()
            .filter(|program| !program.is_empty())
            .ok_or("a command must name a program")?;
        Ok(Self {
            program,
            args: words.collect(),
        })
    }
}
