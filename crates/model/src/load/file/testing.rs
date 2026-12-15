use raddle_testing_jvm::Framework;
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case", rename_all_fields = "kebab-case")]
pub enum FrameworkFile {
    JunitPlatform {
        #[serde(default)]
        include_tags: Vec<String>,
        #[serde(default)]
        exclude_tags: Vec<String>,
    },
    Junit {
        #[serde(default)]
        include_categories: Vec<String>,
        #[serde(default)]
        exclude_categories: Vec<String>,
    },
    Testng {
        #[serde(default)]
        include_groups: Vec<String>,
        #[serde(default)]
        exclude_groups: Vec<String>,
    },
}

impl FrameworkFile {
    fn into_parts(self) -> (Framework, [Vec<String>; 2]) {
        match self {
            Self::JunitPlatform {
                include_tags,
                exclude_tags,
            } => (Framework::JUnitPlatform, [include_tags, exclude_tags]),
            Self::Junit {
                include_categories,
                exclude_categories,
            } => (Framework::JUnit, [include_categories, exclude_categories]),
            Self::Testng {
                include_groups,
                exclude_groups,
            } => (Framework::TestNg, [include_groups, exclude_groups]),
        }
    }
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
    framework: Option<FrameworkFile>,
    ignore_failures: Option<bool>,
}

impl Testing {
    pub fn given(&self) -> impl Iterator<Item = TaskProperty> {
        [
            (TaskProperty::TestClassesDirs, self.classes.is_some()),
            (TaskProperty::Reports, self.reports.is_some()),
            (TaskProperty::Filter, self.filter.is_some()),
            (TaskProperty::TestFramework, self.framework.is_some()),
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
            framework,
            ignore_failures,
        } = self;
        let ReportsFile { junit_xml, html } = reports.unwrap_or_default();
        let FilterFile {
            include_tests_matching,
            exclude_tests_matching,
        } = filter.unwrap_or_default();
        let (framework, [include_tags, exclude_tags]) = framework.map_or_default(FrameworkFile::into_parts);
        let lists = [
            include_tests_matching,
            exclude_tests_matching,
            include_tags,
            exclude_tags,
        ];
        let bounds = [0, 1, 2].map(|end| lists[..=end].iter().map(Vec::len).sum());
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
            selection: (framework, lists.into_iter().flatten().collect(), bounds),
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
            framework: self.test_framework.take(),
            ignore_failures: self.ignore_failures.take(),
        }
    }
}
