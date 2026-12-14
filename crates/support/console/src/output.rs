use std::{
    fmt,
    io::{self, Write},
    mem,
};

use super::{
    config::{CURSOR_UP, ERASE_AREA},
    event::{Event, Line, Target},
    logging::{ConsoleOutput, LogLevel},
    progress::Progress,
    style::{Painted, Palette, Style},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status<S> {
    Plain,
    Outcome(S),
    Failed(S),
}

pub struct Sink<'s> {
    writer: &'s mut dyn Write,
    palette: Palette,
    debug: Option<(Event, &'s mut Line)>,
}

impl Sink<'_> {
    #[must_use]
    pub const fn paint<T>(&self, style: Style, text: T) -> Painted<T> {
        style.paint(text, self.palette)
    }
}

impl Write for Sink<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Self { writer, debug, .. } = self;
        let Some((event, line)) = debug else {
            return writer.write(bytes);
        };
        bytes.split_inclusive(|&byte| byte == b'\n').try_for_each(|text| {
            event.start(line, &mut **writer)?;
            writer.write_all(text)?;
            line.ended(text.ends_with(b"\n"));
            Ok::<_, io::Error>(())
        })?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

struct Stream<'w> {
    writer: &'w mut dyn Write,
    palette: Palette,
    line: Line,
}

pub struct Output<'w> {
    level: LogLevel,
    verbose: bool,
    area: usize,
    separate: bool,
    terminals: (bool, bool),
    colors: bool,
    out: Stream<'w>,
    err: Option<Stream<'w>>,
}

impl<'w> Output<'w> {
    pub fn new(
        (level, console): (LogLevel, ConsoleOutput),
        (out, err): (&'w mut dyn Write, &'w mut dyn Write),
        terminals: (bool, bool),
        colors: bool,
    ) -> Self {
        let sink = |writer| Stream {
            writer,
            palette: Palette::Plain,
            line: Line::FRESH,
        };
        let mut output = Self {
            level,
            verbose: true,
            area: 0,
            separate: false,
            terminals,
            colors,
            out: sink(out),
            err: (!(terminals.0 && terminals.1)).then(|| sink(err)),
        };
        output.configure(level, console);
        output
    }

    pub fn configure(&mut self, level: LogLevel, console: ConsoleOutput) {
        let ((out, err), verbose) = match console {
            ConsoleOutput::Plain => ((false, false), true),
            ConsoleOutput::Auto => (self.terminals, !self.terminals.0),
            ConsoleOutput::Colored | ConsoleOutput::Verbose => ((true, true), true),
            ConsoleOutput::Rich => ((true, true), false),
        };
        let palette = |styled: bool| match (styled, self.colors) {
            (false, _) => Palette::Plain,
            (true, false) => Palette::Bold,
            (true, true) => Palette::Colored,
        };
        let (out, err) = (palette(out), palette(err));
        self.level = level;
        self.verbose = verbose;
        self.out.palette = out;
        if let Some(sink) = &mut self.err {
            sink.palette = err;
        }
    }

    #[must_use]
    pub fn shows(&self, level: LogLevel) -> bool {
        self.level <= level
    }

    #[must_use]
    pub const fn is_verbose(&self) -> bool {
        self.verbose
    }

    pub fn draw<L: fmt::Display + Copy + PartialEq>(&mut self, progress: &Progress<L>) -> io::Result<()> {
        let live = self.terminals.0 && !self.verbose && self.out.palette != Palette::Plain;
        if !live {
            return Ok(());
        }
        self.erase()?;
        if progress.rows() == 0 {
            return self.out.writer.flush();
        }
        let area = progress.render(self.out.palette, cfg!(not(windows)));
        write!(self.out.writer, "{area}")?;
        self.area = progress.rows();
        self.out.writer.flush()
    }

    fn erase(&mut self) -> io::Result<()> {
        let rows = mem::take(&mut self.area);
        if rows == 0 {
            return Ok(());
        }
        let (up, lines) = CURSOR_UP;
        write!(self.out.writer, "{up}{rows}{lines}{ERASE_AREA}")
    }

    pub fn sink(&mut self, event: Event) -> Sink<'_> {
        self.erase().unwrap_or_else(drop);
        let debug = self.level == LogLevel::Debug;
        let stream = match (event.target(), &mut self.err) {
            (Target::Err, Some(err)) => err,
            _ => &mut self.out,
        };
        Sink {
            writer: &mut *stream.writer,
            palette: stream.palette,
            debug: debug.then_some((event, &mut stream.line)),
        }
    }

    pub fn header(
        &mut self,
        event: Event,
        description: impl fmt::Display,
        status: Status<impl fmt::Display>,
        content: bool,
    ) -> io::Result<()> {
        let spacer = if self.separate || content { "\n" } else { "" };
        self.separate = content;
        let (title, state, status) = match status {
            Status::Plain => (Style::Header, Style::Info, None),
            Status::Outcome(status) => (Style::Header, Style::Info, Some(status)),
            Status::Failed(status) => (Style::FailureHeader, Style::Failure, Some(status)),
        };
        let mut out = self.sink(event);
        write!(out, "{spacer}{}", out.paint(title, format_args!("> {description}")))?;
        if let Some(status) = status {
            write!(out, "{}", out.paint(state, format_args!(" {status}")))?;
        }
        writeln!(out)
    }

    pub fn emit(&mut self, event: Event, bytes: &[u8]) -> io::Result<()> {
        self.separate = true;
        self.sink(event).write_all(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::{ConsoleOutput, Event, LogLevel, Output, Status};

    fn render(console: ConsoleOutput, terminals: (bool, bool), colors: bool) -> (String, String, bool) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut output = Output::new((LogLevel::Lifecycle, console), (&mut out, &mut err), terminals, colors);
        let verbose = output.is_verbose();
        output
            .header(Event::HEADER, "Task :a", Status::Failed("FAILED"), false)
            .and_then(|()| writeln!(output.sink(Event::STDERR), "error"))
            .and_then(|()| output.header(Event::HEADER, "Task :b", Status::<&str>::Plain, true))
            .expect("output is writable");
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        (text(out), text(err), verbose)
    }

    #[test]
    fn console_modes_follow_gradles_console_configuration() {
        let plain = render(ConsoleOutput::Plain, (false, false), true);
        let auto = render(ConsoleOutput::Auto, (false, false), true);
        let merged = render(ConsoleOutput::Plain, (true, true), true);
        let rich = render(ConsoleOutput::Rich, (false, false), true);
        let terminal = render(ConsoleOutput::Auto, (true, false), true);
        let stderr = render(ConsoleOutput::Auto, (false, true), true);
        let uncolored = render(ConsoleOutput::Rich, (false, false), false);
        assert_eq!(plain, auto);
        assert_eq!(
            plain,
            ("> Task :a FAILED\n\n> Task :b\n".to_owned(), "error\n".to_owned(), true)
        );
        assert_eq!(merged.0, "> Task :a FAILED\nerror\n\n> Task :b\n");
        assert_eq!(
            rich,
            (
                "\x1b[31;1m> Task :a\x1b[0;39m\x1b[31m FAILED\x1b[39m\n\n\x1b[1m> Task :b\x1b[m\n".to_owned(),
                "error\n".to_owned(),
                false
            )
        );
        assert_eq!((terminal.0 == rich.0, terminal.2), (true, false));
        assert_eq!((stderr.0 == plain.0, stderr.2), (true, true));
        assert_eq!(uncolored.0, "\x1b[1m> Task :a\x1b[m FAILED\n\n\x1b[1m> Task :b\x1b[m\n");
    }

    #[test]
    fn debug_lines_are_stamped_like_gradles_renderer() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut output = Output::new(
            (LogLevel::Debug, ConsoleOutput::Plain),
            (&mut out, &mut err),
            (false, false),
            true,
        );
        write!(output.sink(Event::BUILD), "Starting Build\nIncluded")
            .and_then(|()| writeln!(output.sink(Event::BUILD), " projects"))
            .and_then(|()| write!(output.sink(Event::EVALUATION), "Evaluating"))
            .and_then(|()| output.header(Event::HEADER, "Task :a", Status::<&str>::Plain, false))
            .expect("output is writable");
        let text = String::from_utf8_lossy(&out);
        let stamps = text
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(stamp, rest)| (stamp.len(), stamp.ends_with("+0000"), rest));
        assert_eq!(
            stamps.collect::<Vec<_>>(),
            [
                (
                    28,
                    true,
                    "[INFO] [org.gradle.internal.buildevents.BuildLogger] Starting Build"
                ),
                (
                    28,
                    true,
                    "[INFO] [org.gradle.internal.buildevents.BuildLogger] Included projects"
                ),
                (
                    28,
                    true,
                    "[INFO] [org.gradle.configuration.project.BuildScriptProcessor] Evaluating"
                ),
                (
                    28,
                    true,
                    "[LIFECYCLE] [class org.gradle.internal.buildevents.TaskExecutionLogger] > Task :a"
                ),
            ]
        );
    }
}
