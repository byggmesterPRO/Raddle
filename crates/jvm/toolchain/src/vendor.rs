use serde::Deserialize;
use strum::{EnumIter, IntoEnumIterator, IntoStaticStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, EnumIter, IntoStaticStr)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum KnownVendor {
    Adoptium,
    Adoptopenjdk,
    Amazon,
    Apple,
    Azul,
    Bellsoft,
    GraalVm,
    HewlettPackard,
    Ibm,
    Jetbrains,
    Microsoft,
    Oracle,
    Sap,
    Tencent,
    #[serde(skip)]
    Unknown,
}

impl KnownVendor {
    pub(crate) fn parse(raw: &str) -> Self {
        Self::iter()
            .find(|vendor| {
                let (indicator, patterns, _) = vendor.data();
                <&str>::from(*vendor) == raw
                    || indicator == raw
                    || patterns.iter().any(|pattern| contains_ignoring_case(raw, pattern))
            })
            .unwrap_or(Self::Unknown)
    }

    pub(crate) const fn display_name(self) -> &'static str {
        self.data().2
    }

    const fn data(self) -> (&'static str, &'static [&'static str], &'static str) {
        match self {
            Self::Adoptium => (
                "adoptium",
                &["temurin", "adoptium", "eclipse foundation"],
                "Eclipse Temurin",
            ),
            Self::Adoptopenjdk => ("adoptopenjdk", &["aoj", "adoptopenjdk"], "AdoptOpenJDK"),
            Self::Amazon => ("amazon", &["amazon", "corretto"], "Amazon Corretto"),
            Self::Apple => ("apple", &["apple"], "Apple"),
            Self::Azul => ("azul systems", &["azul", "zulu"], "Azul Zulu"),
            Self::Bellsoft => ("bellsoft", &["bellsoft", "liberica"], "BellSoft Liberica"),
            Self::GraalVm => ("graalvm community", &["graalvm", "graal vm"], "GraalVM Community"),
            Self::HewlettPackard => ("hewlett-packard", &["hp", "hewlett"], "HP-UX"),
            Self::Ibm => (
                "ibm",
                &["ibm", "semeru", "international business machines corporation"],
                "IBM",
            ),
            Self::Jetbrains => ("jetbrains", &["jbr", "jetbrains"], "JetBrains"),
            Self::Microsoft => ("microsoft", &["microsoft"], "Microsoft"),
            Self::Oracle => ("oracle", &["oracle"], "Oracle"),
            Self::Sap => ("sap se", &["sap"], "SAP SapMachine"),
            Self::Tencent => ("tencent", &["tencent", "kona"], "Tencent"),
            Self::Unknown => ("gradle", &["gradle"], "Unknown Vendor"),
        }
    }
}

pub(crate) fn contains_ignoring_case(text: &str, part: &str) -> bool {
    part.is_empty()
        || text
            .as_bytes()
            .windows(part.len())
            .any(|window| window.eq_ignore_ascii_case(part.as_bytes()))
}
