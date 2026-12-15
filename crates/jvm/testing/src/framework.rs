use super::config::{TESTNG_ENGINE, VINTAGE_ENGINE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Framework {
    #[default]
    JUnitPlatform,
    JUnit,
    TestNg,
}

impl Framework {
    pub(crate) const fn engine(self) -> Option<&'static str> {
        match self {
            Self::JUnitPlatform => None,
            Self::JUnit => Some(VINTAGE_ENGINE),
            Self::TestNg => Some(TESTNG_ENGINE),
        }
    }
}
