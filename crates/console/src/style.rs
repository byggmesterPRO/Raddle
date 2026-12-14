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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Palette {
    Plain,
    Bold,
    Colored,
}

impl Style {
    pub(crate) const fn paint<T>(self, text: T, palette: Palette) -> Painted<T> {
        Painted {
            style: self,
            text,
            palette,
        }
    }

    const fn codes(self, palette: Palette) -> (&'static str, &'static str) {
        match (palette, self) {
            (Palette::Plain, _)
            | (Palette::Bold, Self::Info | Self::ProgressStatus | Self::Failure) => ("", ""),
            (Palette::Bold, Self::Header | Self::SuccessHeader | Self::FailureHeader)
            | (Palette::Colored, Self::Header) => (BOLD, RESET),
            (Palette::Colored, Self::Info | Self::ProgressStatus) => (YELLOW, DEFAULT_COLOR),
            (Palette::Colored, Self::SuccessHeader) => (GREEN_BOLD, RESET_COLOR),
            (Palette::Colored, Self::Failure) => (RED, DEFAULT_COLOR),
            (Palette::Colored, Self::FailureHeader) => (RED_BOLD, RESET_COLOR),
        }
    }
}

pub struct Painted<T> {
    style: Style,
    text: T,
    palette: Palette,
}

impl<T: fmt::Display> fmt::Display for Painted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (on, off) = self.style.codes(self.palette);
        write!(f, "{on}{}{off}", self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::{Palette, Style};

    #[test]
    fn styles_use_gradles_default_colors_and_keep_bold_without_color() {
        let styles = [
            Style::Header,
            Style::Info,
            Style::SuccessHeader,
            Style::Failure,
            Style::FailureHeader,
        ];
        let painted = |palette| styles.map(|style| style.paint("x", palette).to_string());
        assert_eq!(
            painted(Palette::Colored),
            [
                "\x1b[1mx\x1b[m",
                "\x1b[33mx\x1b[39m",
                "\x1b[32;1mx\x1b[0;39m",
                "\x1b[31mx\x1b[39m",
                "\x1b[31;1mx\x1b[0;39m",
            ]
        );
        assert_eq!(
            painted(Palette::Bold),
            ["\x1b[1mx\x1b[m", "x", "\x1b[1mx\x1b[m", "x", "\x1b[1mx\x1b[m"]
        );
        assert_eq!(painted(Palette::Plain), ["x"; 5]);
    }
}
