use raddle_model::{Argument, Builtin, Path, TaskId, TaskOption};
use raddle_wrapper::{Misconfigured, Wrapper};
use serde::{Deserialize, Serialize};

use super::{
    PlanError, Purpose,
    selection::{Request, Selector},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Invocation<'a> {
    BuildEnvironment,
    Dependencies {
        #[serde(borrow)]
        configuration: Option<&'a str>,
    },
    DependencyInsight {
        #[serde(borrow)]
        configuration: Option<&'a str>,
        #[serde(borrow)]
        dependency: Option<&'a str>,
        single_path: bool,
        all_variants: bool,
    },
    Help(#[serde(borrow)] Option<TaskHelp<'a>>),
    Projects,
    Properties {
        #[serde(borrow)]
        property: Option<&'a str>,
    },
    Tasks {
        all: bool,
    },
    Wrapper(#[serde(borrow)] Wrapper<'a>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskHelp<'a> {
    path: &'a str,
    tasks: Vec<TaskId>,
}

impl<'a> TaskHelp<'a> {
    #[must_use]
    pub const fn path(&self) -> &'a str {
        self.path
    }

    #[must_use]
    pub fn tasks(&self) -> &[TaskId] {
        &self.tasks
    }
}

impl Invocation<'_> {
    #[must_use]
    pub const fn default_for(builtin: Builtin) -> Self {
        match builtin {
            Builtin::BuildEnvironment => Self::BuildEnvironment,
            Builtin::Dependencies => Self::Dependencies { configuration: None },
            Builtin::DependencyInsight => Self::DependencyInsight {
                configuration: None,
                dependency: None,
                single_path: false,
                all_variants: false,
            },
            Builtin::Help => Self::Help(None),
            Builtin::Projects => Self::Projects,
            Builtin::Properties => Self::Properties { property: None },
            Builtin::Tasks => Self::Tasks { all: false },
            Builtin::Wrapper => Self::Wrapper(Wrapper::DEFAULT),
        }
    }
}

pub fn invocation<'t>(
    builtin: Builtin,
    arguments: &[Argument<'t>],
    (selector, task): (&Selector, &Path),
) -> Result<Invocation<'t>, PlanError> {
    let value = |wanted: TaskOption| {
        arguments
            .iter()
            .find(|(option, _)| *option == wanted)
            .map(|(_, value)| *value)
    };
    match builtin {
        Builtin::BuildEnvironment => Ok(Invocation::BuildEnvironment),
        Builtin::Dependencies => Ok(Invocation::Dependencies {
            configuration: value(TaskOption::Configuration).flatten(),
        }),
        Builtin::DependencyInsight => Ok(Invocation::DependencyInsight {
            configuration: value(TaskOption::InsightConfiguration).flatten(),
            dependency: value(TaskOption::Dependency).flatten(),
            single_path: value(TaskOption::SinglePath).is_some(),
            all_variants: value(TaskOption::AllVariants).is_some(),
        }),
        Builtin::Help => value(TaskOption::Task)
            .flatten()
            .map(|path| {
                selector
                    .select(Request::new(path, Purpose::Run))
                    .map(|tasks| TaskHelp { path, tasks })
            })
            .transpose()
            .map(Invocation::Help),
        Builtin::Projects => Ok(Invocation::Projects),
        Builtin::Properties => Ok(Invocation::Properties {
            property: value(TaskOption::Property).flatten(),
        }),
        Builtin::Tasks => Ok(Invocation::Tasks {
            all: value(TaskOption::All).is_some(),
        }),
        Builtin::Wrapper => Wrapper::configure(arguments)
            .map(Invocation::Wrapper)
            .map_err(|misconfigured| match misconfigured {
                Misconfigured::Option(option, cause) => PlanError::OptionValue {
                    option,
                    task: task.to_string(),
                    cause,
                },
                Misconfigured::Version(error) => PlanError::Version(error),
            }),
    }
}
