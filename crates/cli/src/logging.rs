use std::str::FromStr;

use clap::{ArgAction, ArgMatches, Args, Command, FromArgMatches, arg};
use miette::{Result, miette};
use raddle_console::{ConsoleOutput, LogLevel};
use raddle_model::{Properties, Scope};
use strum::EnumString;

use super::config::{
    CONSOLE_PROPERTY, LEVEL_FLAGS, LOG_LEVEL_HINT, LOG_LEVEL_NAMES, LOG_LEVEL_PROPERTY, WARNING_MODE_PROPERTY,
};

#[derive(Debug, Clone, Copy, EnumString)]
#[strum(ascii_case_insensitive)]
enum WarningMode {
    All,
    Fail,
    Summary,
    None,
}

#[derive(Debug, Default)]
pub struct Logging {
    level: Option<LogLevel>,
    console: Option<ConsoleOutput>,
}

impl Logging {
    pub fn initial(&self) -> (LogLevel, ConsoleOutput) {
        (
            self.level.unwrap_or(LogLevel::Lifecycle),
            self.console.unwrap_or_default(),
        )
    }

    pub fn configured(&self, properties: &Properties) -> Result<(LogLevel, ConsoleOutput)> {
        let property = |name| properties.get(Scope::Build, name);
        let invalid = |name: &str, value: &str| miette!("Value '{value}' given for {name} Gradle property is invalid");
        let level = property(LOG_LEVEL_PROPERTY).map(|value| {
            LOG_LEVEL_NAMES
                .iter()
                .position(|name| value.eq_ignore_ascii_case(name))
                .map(|index| LogLevel::ALL[index])
                .ok_or_else(|| {
                    miette!(
                        "Value '{value}' given for {LOG_LEVEL_PROPERTY} Gradle property is invalid ({LOG_LEVEL_HINT})"
                    )
                })
        });
        let console = property(CONSOLE_PROPERTY)
            .map(|value| ConsoleOutput::from_str(value).map_err(|_| invalid(CONSOLE_PROPERTY, value)));
        if let Some(value) = property(WARNING_MODE_PROPERTY).filter(|value| WarningMode::from_str(value).is_err()) {
            return Err(invalid(WARNING_MODE_PROPERTY, value));
        }
        let (level, console) = (self.level.map(Ok).or(level), self.console.map(Ok).or(console));
        Ok((
            level.transpose()?.unwrap_or(LogLevel::Lifecycle),
            console.transpose()?.unwrap_or_default(),
        ))
    }
}

fn option<T: FromStr + 'static>(
    name: &'static str,
) -> impl Fn(&str) -> Result<T, String> + Clone + Send + Sync + 'static {
    move |value| {
        T::from_str(value).map_err(|_| format!("Argument value '{value}' given for --{name} option is invalid"))
    }
}

impl FromArgMatches for Logging {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut logging = Self::default();
        logging.update_from_arg_matches(matches)?;
        Ok(logging)
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        self.level = LEVEL_FLAGS
            .into_iter()
            .zip([LogLevel::Quiet, LogLevel::Warn, LogLevel::Info, LogLevel::Debug])
            .find(|(id, _)| matches.get_flag(id))
            .map(|(_, level)| level);
        self.console = matches.get_one::<ConsoleOutput>("console").copied();
        Ok(())
    }
}

impl Args for Logging {
    fn augment_args(command: Command) -> Command {
        let exclusive = |id: &'static str| LEVEL_FLAGS.into_iter().filter(move |other| *other != id);
        command.args([
            arg!(-q --quiet "Logs errors only.")
                .action(ArgAction::SetTrue)
                .overrides_with_all(exclusive("quiet")),
            arg!(-w --warn "Sets the log level to warn.")
                .action(ArgAction::SetTrue)
                .overrides_with_all(exclusive("warn")),
            arg!(-i --info "Sets the log level to info.")
                .action(ArgAction::SetTrue)
                .overrides_with_all(exclusive("info")),
            arg!(-d --debug "Sets log level to debug. Includes the normal stacktrace.")
                .action(ArgAction::SetTrue)
                .overrides_with_all(exclusive("debug")),
            arg!(--console <VALUE>)
                .help(
                    "Specifies which type of console output to generate. \
                     Supported values are 'plain', 'colored', 'auto' (default), 'rich', or 'verbose'.",
                )
                .value_parser(option::<ConsoleOutput>("console"))
                .overrides_with("console"),
            arg!(--"warning-mode" <VALUE>)
                .help(
                    "Specifies which mode of warnings to generate. \
                     Supported values are 'all', 'fail', 'summary' (default), or 'none'.",
                )
                .value_parser(option::<WarningMode>("warning-mode"))
                .overrides_with("warning-mode"),
        ])
    }

    fn augment_args_for_update(command: Command) -> Command {
        Self::augment_args(command)
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use clap::Parser;
    use raddle_console::{ConsoleOutput, LogLevel};
    use raddle_model::{StartParameter, load};
    use raddle_testing::{assert_fixture_snapshot, indoc, unpack};

    use super::Logging;

    #[derive(Parser)]
    struct Probe {
        #[command(flatten)]
        logging: Logging,
    }

    fn parse(arguments: &[&str]) -> Result<Logging, clap::Error> {
        Probe::try_parse_from(iter::once("raddle").chain(arguments.iter().copied())).map(|probe| probe.logging)
    }

    #[test]
    fn the_last_log_level_option_wins_like_gradle() {
        let level = |arguments: &[&str]| parse(arguments).map(|logging| logging.initial().0).ok();
        assert_eq!(level(&[]), Some(LogLevel::Lifecycle));
        assert_eq!(level(&["-q", "-i"]), Some(LogLevel::Info));
        assert_eq!(level(&["--debug", "-w"]), Some(LogLevel::Warn));
        assert_eq!(level(&["-i", "--quiet"]), Some(LogLevel::Quiet));
    }

    #[test]
    fn console_options_override_gradle_properties_like_gradle() {
        let fixture = indoc! {r"
            --- build.toml
            --- gradle.properties
            org.gradle.console=Rich
            org.gradle.logging.level=info
        "};
        let invalid = indoc! {r"
            --- build.toml
            --- gradle.properties
            org.gradle.warning.mode=loud
        "};
        let configured = |fixture: &str, arguments: &[&str]| {
            let dir = unpack(fixture).expect("fixture unpacks");
            let (build, _) = load(dir.path(), StartParameter::default()).expect("build loads");
            let logging = parse(arguments).expect("arguments parse");
            format!(
                "{arguments:?} => {:?}",
                logging
                    .configured(build.properties())
                    .map_err(|error| error.to_string())
            )
        };
        let rejected = |arguments: &[&str]| {
            parse(arguments)
                .err()
                .map_or_else(String::new, |error| error.to_string())
        };
        let out = [
            configured(fixture, &[]),
            configured(fixture, &["--console", "PLAIN", "-q"]),
            configured(fixture, &["--console=verbose", "--console=colored"]),
            configured(invalid, &["--warning-mode", "all"]),
            rejected(&["--console", "fancy"]),
            rejected(&["--warning-mode", "loud"]),
        ];
        assert_eq!(
            parse(&[]).map(|logging| logging.initial().1).ok(),
            Some(ConsoleOutput::Auto)
        );
        assert_fixture_snapshot!(fixture, out.join("\n"));
    }
}
