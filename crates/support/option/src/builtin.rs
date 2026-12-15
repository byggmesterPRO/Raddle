use std::{borrow::Cow, fmt};

use strum::{EnumIter, IntoEnumIterator};

use super::{
    TaskOption,
    config::{BUILD_SETUP_GROUP, HELP_GROUP},
};

#[must_use]
pub fn builtins(build_root: bool) -> impl Iterator<Item = Builtin> {
    Builtin::iter().filter(move |&builtin| build_root || builtin != Builtin::Wrapper)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter)]
pub enum Builtin {
    BuildEnvironment,
    Dependencies,
    DependencyInsight,
    Help,
    Projects,
    Properties,
    Tasks,
    Wrapper,
}

impl Builtin {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BuildEnvironment => "buildEnvironment",
            Self::Dependencies => "dependencies",
            Self::DependencyInsight => "dependencyInsight",
            Self::Help => "help",
            Self::Projects => "projects",
            Self::Properties => "properties",
            Self::Tasks => "tasks",
            Self::Wrapper => "wrapper",
        }
    }

    #[must_use]
    pub const fn group(self) -> &'static str {
        match self {
            Self::Wrapper => BUILD_SETUP_GROUP,
            Self::BuildEnvironment
            | Self::Dependencies
            | Self::DependencyInsight
            | Self::Help
            | Self::Projects
            | Self::Properties
            | Self::Tasks => HELP_GROUP,
        }
    }

    #[must_use]
    pub const fn options(self) -> &'static [TaskOption] {
        match self {
            Self::BuildEnvironment | Self::Projects => &[TaskOption::Rerun],
            Self::Dependencies => &[TaskOption::Configuration, TaskOption::Rerun],
            Self::DependencyInsight => &[
                TaskOption::AllVariants,
                TaskOption::InsightConfiguration,
                TaskOption::Dependency,
                TaskOption::Rerun,
                TaskOption::SinglePath,
            ],
            Self::Help => &[TaskOption::Task, TaskOption::Rerun],
            Self::Properties => &[TaskOption::Property, TaskOption::Rerun],
            Self::Tasks => &[TaskOption::All, TaskOption::Rerun],
            Self::Wrapper => &[
                TaskOption::DistributionType,
                TaskOption::GradleDistributionSha256Sum,
                TaskOption::GradleDistributionUrl,
                TaskOption::GradleVersion,
                TaskOption::NetworkTimeout,
                TaskOption::Rerun,
                TaskOption::Retries,
                TaskOption::RetryBackOffMs,
                TaskOption::ValidateUrl,
                TaskOption::NoValidateUrl,
            ],
        }
    }

    #[must_use]
    pub const fn caching_disabled(self) -> &'static str {
        match self {
            Self::BuildEnvironment | Self::DependencyInsight | Self::Help => {
                "Produces only non-cacheable console output"
            }
            Self::Dependencies | Self::Projects | Self::Properties | Self::Tasks => "Not worth caching",
            Self::Wrapper => "Updating the wrapper is not worth caching",
        }
    }

    #[must_use]
    pub const fn untracked(self) -> Option<&'static str> {
        match self {
            Self::Dependencies | Self::Projects | Self::Properties | Self::Tasks => {
                Some("Uses the whole project state as an input")
            }
            Self::BuildEnvironment | Self::DependencyInsight | Self::Help | Self::Wrapper => None,
        }
    }

    #[must_use]
    pub const fn type_name(self) -> (&'static str, &'static str) {
        match self {
            Self::BuildEnvironment => ("BuildEnvironmentReportTask", "raddle.BuildEnvironmentReportTask"),
            Self::Dependencies => ("DependencyReportTask", "raddle.DependencyReportTask"),
            Self::DependencyInsight => ("DependencyInsightReportTask", "raddle.DependencyInsightReportTask"),
            Self::Help => ("Help", "raddle.Help"),
            Self::Projects => ("ProjectReportTask", "raddle.ProjectReportTask"),
            Self::Properties => ("PropertyReportTask", "raddle.PropertyReportTask"),
            Self::Tasks => ("TaskReportTask", "raddle.TaskReportTask"),
            Self::Wrapper => ("Wrapper", "raddle.Wrapper"),
        }
    }

    #[must_use]
    pub fn description(self, project: impl fmt::Display, has_children: bool) -> Cow<'static, str> {
        match (self, has_children) {
            (Self::BuildEnvironment, _) => {
                Cow::Owned(format!("Displays all buildscript dependencies declared in {project}."))
            }
            (Self::Dependencies, _) => Cow::Owned(format!("Displays all dependencies declared in {project}.")),
            (Self::DependencyInsight, _) => {
                Cow::Owned(format!("Displays the insight into a specific dependency in {project}."))
            }
            (Self::Help, _) => Cow::Borrowed("Displays a help message."),
            (Self::Projects, _) => Cow::Owned(format!("Displays the sub-projects of {project}.")),
            (Self::Properties, _) => Cow::Owned(format!("Displays the properties of {project}.")),
            (Self::Tasks, false) => Cow::Owned(format!("Displays the tasks runnable from {project}.")),
            (Self::Tasks, true) => Cow::Owned(format!(
                "Displays the tasks runnable from {project} (some of the displayed tasks may belong to subprojects)."
            )),
            (Self::Wrapper, _) => Cow::Borrowed("Generates Gradle wrapper files."),
        }
    }
}
