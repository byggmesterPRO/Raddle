use strum::EnumString;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug,
    Info,
    Lifecycle,
    Warn,
    Quiet,
}

impl LogLevel {
    pub const ALL: [Self; 5] = [Self::Debug, Self::Info, Self::Lifecycle, Self::Warn, Self::Quiet];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, EnumString)]
#[strum(ascii_case_insensitive)]
pub enum ConsoleOutput {
    Plain,
    Colored,
    #[default]
    Auto,
    Rich,
    Verbose,
}
