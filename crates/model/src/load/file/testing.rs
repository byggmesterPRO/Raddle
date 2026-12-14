use serde::Deserialize;

use super::{
    Action, FilePattern, FileSource, Implementation, MissingValue, Notations, Resolve, TaskFile, TaskProperty,
    TaskType, Test, Unresolved, files,
};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct FilterFile {
    #[serde(default)]
    include_tests_matching: Vec<String>,
    #[serde(default)]
    exclude_tests_matching: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ReportsFile {
    junit_xml: Option<String>,
    html: Option<String>,
}

impl ReportsFile {
    pub(super) fn merged(base: Option<Self>, more: Option<Self>) -> Option<Self> {
        match (base, more) {
            (Some(base), Some(more)) => Some(Self {
                junit_xml: more.junit_xml.or(base.junit_xml),
                html: more.html.or(base.html),
            }),
            (base, more) => more.or(base),
        }
    }
}

pub struct Testing {
    classes: Notations,
    reports: Option<ReportsFile>,
    filter: Option<FilterFile>,
    ignore_failures: Option<bool>,
}

impl Testing {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::TestClassesDirs, self.classes.is_some()),
            (TaskProperty::Reports, self.reports.is_some()),
            (TaskProperty::Filter, self.filter.is_some()),
            (TaskProperty::IgnoreFailures, self.ignore_failures.is_some()),
        ]
        .into_iter()
        .filter_map(|(property, given)| given.then_some(property))
    }

    pub fn test(self, classpath: Vec<FileSource>, resolver: &impl Resolve) -> Result<Implementation, Unresolved> {
        let Self {
            classes,
            reports,
            filter,
            ignore_failures,
        } = self;
        let ReportsFile { junit_xml, html } = reports.unwrap_or_default();
        let FilterFile {
            include_tests_matching,
            exclude_tests_matching,
        } = filter.unwrap_or_default();
        let (Some(junit_xml), Some(html)) = (junit_xml, html) else {
            return Ok(Implementation::Invalid(MissingValue::new(
                TaskType::Test,
                TaskProperty::Reports,
            )));
        };
        Ok(Implementation::Action(Action::Test(Test {
            classes: files(classes, resolver)?,
            classpath,
            reports: [junit_xml, html].map(FilePattern::path),
            includes: include_tests_matching,
            excludes: exclude_tests_matching,
            ignore_failures: ignore_failures.unwrap_or_default(),
        })))
    }
}

impl TaskFile {
    pub(super) const fn testing(&mut self) -> Testing {
        Testing {
            classes: self.test_classes_dirs.take(),
            reports: self.reports.take(),
            filter: self.filter.take(),
            ignore_failures: self.ignore_failures.take(),
        }
    }
}
