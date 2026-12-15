use std::{
    fmt,
    iter::{self, Peekable},
};

use miette::Diagnostic;
use strum::{EnumIter, IntoEnumIterator};
use thiserror::Error;

mod builtin;
mod config;

pub use builtin::{Builtin, builtins};
use config::{DISTRIBUTION_TYPES, PREFIX, SHORT, VALUE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, EnumIter)]
pub enum TaskOption {
    All,
    AllVariants,
    Configuration,
    InsightConfiguration,
    Dependency,
    DistributionType,
    GradleDistributionSha256Sum,
    GradleDistributionUrl,
    GradleVersion,
    NetworkTimeout,
    NoValidateUrl,
    Property,
    Rerun,
    Retries,
    RetryBackOffMs,
    SinglePath,
    Task,
    Tests,
    ValidateUrl,
}

impl fmt::Display for TaskOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl TaskOption {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::AllVariants => "all-variants",
            Self::Configuration | Self::InsightConfiguration => "configuration",
            Self::Dependency => "dependency",
            Self::DistributionType => "distribution-type",
            Self::GradleDistributionSha256Sum => "gradle-distribution-sha256-sum",
            Self::GradleDistributionUrl => "gradle-distribution-url",
            Self::GradleVersion => "gradle-version",
            Self::NetworkTimeout => "network-timeout",
            Self::NoValidateUrl => "no-validate-url",
            Self::Property => "property",
            Self::Rerun => "rerun",
            Self::Retries => "retries",
            Self::RetryBackOffMs => "retry-back-off-ms",
            Self::SinglePath => "single-path",
            Self::Task => "task",
            Self::Tests => "tests",
            Self::ValidateUrl => "validate-url",
        }
    }

    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::All => "Show additional tasks and detail.",
            Self::AllVariants => "Show all variants of each dependency",
            Self::Configuration => "The configuration to generate the report for.",
            Self::Dependency => "Shows the details of given dependency.",
            Self::DistributionType => "The type of the Gradle distribution to be used by the wrapper.",
            Self::GradleDistributionSha256Sum => "The SHA-256 hash sum of the gradle distribution.",
            Self::GradleDistributionUrl => "The URL to download the Gradle distribution from.",
            Self::GradleVersion => {
                "The version of the Gradle distribution required by the wrapper. The following labels are allowed: latest, release-candidate, release-milestone, release-nightly, and nightly."
            }
            Self::InsightConfiguration => "Looks for the dependency in given configuration.",
            Self::NetworkTimeout => "Timeout in ms to use when the wrapper is performing network operations.",
            Self::NoValidateUrl => "Disables option --validate-url.",
            Self::Property => "A specific property to output",
            Self::Rerun => "Causes the task to be re-run even if up-to-date.",
            Self::Retries => "The number of download retries.",
            Self::RetryBackOffMs => "The initial back off in milliseconds between retries (doubles on each failure).",
            Self::SinglePath => "Show at most one path to each dependency",
            Self::Task => "The task to show help for.",
            Self::Tests => {
                "Sets test class or method name to be included (in addition to the test task filters), '*' is supported."
            }
            Self::ValidateUrl => "Sets task to validate the configured distribution url.",
        }
    }

    #[must_use]
    pub const fn values(self) -> &'static [&'static str] {
        if matches!(self, Self::DistributionType) {
            DISTRIBUTION_TYPES
        } else {
            &[]
        }
    }

    const fn takes_value(self) -> bool {
        !matches!(
            self,
            Self::All | Self::AllVariants | Self::NoValidateUrl | Self::Rerun | Self::SinglePath | Self::ValidateUrl
        )
    }
}

pub type Argument<'t> = (TaskOption, Option<&'t str>);

#[derive(Debug, Error, Diagnostic)]
pub enum OptionError {
    #[error("Unknown command-line option '{0}'.")]
    #[diagnostic(code(raddle::unknown_option))]
    Unknown(String),
    #[error("No argument was provided for command-line option '--{name}' with description: '{description}'")]
    #[diagnostic(code(raddle::missing_argument))]
    Missing {
        name: &'static str,
        description: &'static str,
    },
    #[error("An empty argument was provided for command-line option '--{0}'.")]
    #[diagnostic(code(raddle::empty_argument))]
    Empty(&'static str),
    #[error("Command-line option '--{0}' does not take an argument.")]
    #[diagnostic(code(raddle::unexpected_argument))]
    Unexpected(&'static str),
    #[error("Multiple arguments were provided for command-line option '--{0}'.")]
    #[diagnostic(code(raddle::multiple_arguments))]
    Multiple(&'static str),
    #[error("{0}")]
    #[diagnostic(code(raddle::invalid_argument))]
    Invalid(String),
}

impl OptionError {
    #[must_use]
    pub fn dependency(notation: &str) -> Self {
        Self::Invalid(format!(
            "Cannot convert the provided notation to an object of type Spec: {notation}.\nThe following types/formats are supported:\n  - Instances of Spec.\n  - Closure that returns boolean and takes a single DependencyResult as a parameter.\n  - Non-empty String or CharSequence value, for example 'some-lib' or 'org.libs:some-lib'.\n\nPlease check the input for the DependencyInsight.dependency element."
        ))
    }

    #[must_use]
    pub fn unknown(token: Token) -> Self {
        Self::Unknown(match token {
            Token::Long { name, .. } => format!("{PREFIX}{name}"),
            Token::Short(text) => format!("{SHORT}{}", text.chars().next().unwrap_or_default()),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token<'t> {
    Long { name: &'t str, value: Option<&'t str> },
    Short(&'t str),
}

impl<'t> Token<'t> {
    #[must_use]
    pub fn parse(text: &'t str) -> Option<Self> {
        if let Some(long) = text.strip_prefix(PREFIX) {
            let (name, value) = long
                .split_once(VALUE)
                .map_or((long, None), |(name, value)| (name, Some(value)));
            return Some(Self::Long { name, value });
        }
        text.strip_prefix(SHORT)
            .filter(|rest| !rest.is_empty())
            .map(Self::Short)
    }
}

pub fn parse<'t>(
    accepted: impl Fn(TaskOption) -> bool,
    tokens: &mut Peekable<impl Iterator<Item = &'t str>>,
) -> Result<Vec<Argument<'t>>, OptionError> {
    let arguments = iter::from_fn(|| {
        let token = tokens.peek().copied().and_then(Token::parse)?;
        tokens.next();
        Some(argument(token, tokens, &accepted))
    })
    .collect::<Result<Vec<_>, _>>()?;
    let values = |option: TaskOption| {
        arguments
            .iter()
            .filter(|(seen, value)| *seen == option && value.is_some())
            .count()
    };
    let repeated = TaskOption::iter().find(|&option| option != TaskOption::Tests && values(option) > 1);
    repeated.map_or(Ok(arguments), |option| Err(OptionError::Multiple(option.name())))
}

fn argument<'t>(
    token: Token<'t>,
    tokens: &mut Peekable<impl Iterator<Item = &'t str>>,
    accepted: impl Fn(TaskOption) -> bool,
) -> Result<Argument<'t>, OptionError> {
    let (name, inline) = match token {
        Token::Long { name, value } => (name, value),
        Token::Short(name) => (name, None),
    };
    let option = TaskOption::iter()
        .find(|option| option.name() == name && accepted(*option))
        .ok_or_else(|| OptionError::unknown(token))?;
    let value = match (option.takes_value(), inline) {
        (false, Some(_)) => return Err(OptionError::Unexpected(option.name())),
        (false, None) => return Ok((option, None)),
        (true, Some(value)) => value,
        (true, None) => tokens
            .next_if(|value| Token::parse(value).is_none())
            .ok_or_else(|| OptionError::Missing {
                name: option.name(),
                description: option.description(),
            })?,
    };
    if value.is_empty() {
        return Err(OptionError::Empty(option.name()));
    }
    Ok((option, Some(value)))
}
