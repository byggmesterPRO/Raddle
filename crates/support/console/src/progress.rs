use std::{
    fmt::{self, Display, Write},
    iter,
    time::Instant,
};

use raddle_text::terse;

use super::{
    config::{
        ASCII_BAR, ASCII_COMPLETE, ASCII_INCOMPLETE, EIGHTHS, EXECUTING, IDLE, MAX_WORK_LINES, PROGRESS_BAR_WIDTH,
        TIME_SHOWN_AFTER, UNICODE_BAR, UNICODE_BLOCKS, WORK_PREFIX,
    },
    style::{Palette, Style},
};

pub struct Progress<L> {
    total: usize,
    done: usize,
    failing: bool,
    started: Instant,
    workers: Vec<Option<(L, Instant)>>,
}

impl<L: Display + Copy + PartialEq> Progress<L> {
    #[must_use]
    pub fn new(total: usize, workers: usize) -> Self {
        Self {
            total,
            done: 0,
            failing: false,
            started: Instant::now(),
            workers: vec![None; workers.min(MAX_WORK_LINES)],
        }
    }

    pub fn start(&mut self, label: L) {
        if let Some(slot) = self.workers.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some((label, Instant::now()));
        }
    }

    pub fn finish(&mut self, label: L, failed: bool) {
        if let Some(slot) = self
            .workers
            .iter_mut()
            .find(|slot| slot.is_some_and(|(running, _)| running == label))
        {
            *slot = None;
        }
        self.done += 1;
        self.failing |= failed;
    }

    pub fn close(&mut self) {
        self.total = 0;
        self.workers.clear();
    }

    pub(crate) const fn rows(&self) -> usize {
        if self.total == 0 { 0 } else { 1 + self.workers.len() }
    }

    pub(crate) fn render(&self, palette: Palette, unicode: bool) -> impl Display {
        fmt::from_fn(move |f| {
            let ratio = if self.done > self.total {
                (PROGRESS_BAR_WIDTH - 1) * EIGHTHS
            } else {
                (self.done * PROGRESS_BAR_WIDTH * EIGHTHS)
                    .checked_div(self.total)
                    .unwrap_or_default()
            };
            let percent = (self.done * 100).checked_div(self.total).unwrap_or_default();
            let ((prefix, suffix), bar) = if unicode {
                let cells = (0..PROGRESS_BAR_WIDTH)
                    .map(|cell| UNICODE_BLOCKS[ratio.saturating_sub(cell * EIGHTHS).min(EIGHTHS)]);
                (UNICODE_BAR, Cells::Unicode(cells))
            } else {
                (ASCII_BAR, Cells::Ascii(ratio / EIGHTHS))
            };
            let colored = if self.failing {
                Style::FailureHeader
            } else {
                Style::SuccessHeader
            };
            write!(f, "{}", Style::Header.paint(prefix, palette))?;
            match bar {
                Cells::Unicode(cells) => write!(
                    f,
                    "{}",
                    colored.paint(
                        fmt::from_fn(|f| cells.clone().try_for_each(|cell| f.write_char(cell))),
                        palette
                    )
                )?,
                Cells::Ascii(completed) => {
                    let remaining = PROGRESS_BAR_WIDTH - completed;
                    write!(f, "{}", colored.paint(repeated(ASCII_COMPLETE, completed), palette))?;
                    write!(
                        f,
                        "{}",
                        Style::Header.paint(repeated(ASCII_INCOMPLETE, remaining), palette)
                    )?;
                }
            }
            let elapsed = terse(self.started.elapsed());
            writeln!(
                f,
                "{}",
                Style::Header.paint(format_args!("{suffix} {percent}% {EXECUTING} [{elapsed}]"), palette)
            )?;
            self.workers.iter().try_for_each(|slot| match slot {
                None => writeln!(f, "{IDLE}"),
                Some((label, started)) => {
                    write!(
                        f,
                        "{}",
                        Style::Header.paint(format_args!("{WORK_PREFIX}{label}"), palette)
                    )?;
                    let elapsed = started.elapsed();
                    if elapsed >= TIME_SHOWN_AFTER {
                        write!(f, "  {}", terse(elapsed))?;
                    }
                    f.write_char('\n')
                }
            })
        })
    }
}

enum Cells<I> {
    Unicode(I),
    Ascii(usize),
}

fn repeated(character: char, count: usize) -> impl Display {
    fmt::from_fn(move |f| iter::repeat_n(character, count).try_for_each(|character| f.write_char(character)))
}

#[cfg(test)]
mod tests {
    use super::{Palette, Progress};

    fn rendered(progress: &Progress<&str>, unicode: bool) -> String {
        let text = progress.render(Palette::Plain, unicode).to_string();
        text.lines()
            .map(|line| line.split_once(" [").map_or(line, |(kept, _)| kept))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn progress_area_renders_like_gradles_progress_bar() {
        let mut progress = Progress::new(3, 8);
        progress.start(":a");
        progress.start(":b");
        progress.finish(":a", false);
        assert_eq!(
            rendered(&progress, true),
            "│█████··········│ 33% EXECUTING\n> IDLE\n> :b\n> IDLE\n> IDLE"
        );
        progress.finish(":b", true);
        assert_eq!(
            rendered(&progress, false),
            "[##########.....] 66% EXECUTING\n> IDLE\n> IDLE\n> IDLE\n> IDLE"
        );
    }
}
