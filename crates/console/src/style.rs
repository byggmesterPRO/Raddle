use std::fmt;

use super::config::{BOLD, DEFAULT_COLOR, GREEN_BOLD, RED, RED_BOLD, RESET, RESET_COLOR, YELLOW};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Header,
    Info,
    ProgressStatus,
    SuccessHeader,
    Failure,
    FailureHeader,
}

impl Style {
    #[must_use]
    pub const fn paint<T>(self, text: T, colored: bool) -> Painted<T> {
        Painted {
            style: self,
            text,
            colored,
        }
    }

    const fn codes(self) -> (&'static str, &'static str) {
        match self {
            Self::Header => (BOLD, RESET),
            Self::Info | Self::ProgressStatus => (YELLOW, DEFAULT_COLOR),
            Self::SuccessHeader => (GREEN_BOLD, RESET_COLOR),
            Self::Failure => (RED, DEFAULT_COLOR),
            Self::FailureHeader => (RED_BOLD, RESET_COLOR),
        }
    }
}

pub struct Painted<T> {
    style: Style,
    text: T,
    colored: bool,
}

impl<T: fmt::Display> fmt::Display for Painted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (on, off) = if self.colored { self.style.codes() } else { ("", "") };
        write!(f, "{on}{}{off}", self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::Style;

    #[test]
    fn styles_use_gradles_default_colors() {
        let painted = [
            Style::Header,
            Style::Info,
            Style::SuccessHeader,
            Style::Failure,
            Style::FailureHeader,
        ]
        .map(|style| style.paint("x", true).to_string());
        assert_eq!(
            painted,
            [
                "\x1b[1mx\x1b[m",
                "\x1b[33mx\x1b[39m",
                "\x1b[32;1mx\x1b[0;39m",
                "\x1b[31mx\x1b[39m",
                "\x1b[31;1mx\x1b[0;39m",
            ]
        );
        assert_eq!(Style::Header.paint("x", false).to_string(), "x");
    }
}
