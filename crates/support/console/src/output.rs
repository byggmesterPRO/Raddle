use std::{
    fmt,
    io::{self, Write},
};

use super::{
    logging::{ConsoleOutput, LogLevel},
    style::{Painted, Palette, Style},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Out,
    Err,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status<S> {
    Plain,
    Outcome(S),
    Failed(S),
}

pub struct Sink<'s> {
    writer: &'s mut dyn Write,
    palette: Palette,
}

impl Sink<'_> {
    #[must_use]
    pub const fn paint<T>(&self, style: Style, text: T) -> Painted<T> {
        style.paint(text, self.palette)
    }
}

impl Write for Sink<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.writer.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

pub struct Output<'w> {
    level: LogLevel,
    verbose: bool,
    separate: bool,
    terminals: (bool, bool),
    colors: bool,
    out: Sink<'w>,
    err: Option<Sink<'w>>,
}

impl<'w> Output<'w> {
    pub fn new(
        (level, console): (LogLevel, ConsoleOutput),
        (out, err): (&'w mut dyn Write, &'w mut dyn Write),
        terminals: (bool, bool),
        colors: bool,
    ) -> Self {
        let sink = |writer| Sink {
            writer,
            palette: Palette::Plain,
        };
        let mut output = Self {
            level,
            verbose: true,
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

    pub fn sink(&mut self, target: Target) -> Sink<'_> {
        let sink = match (target, &mut self.err) {
            (Target::Err, Some(err)) => err,
            _ => &mut self.out,
        };
        Sink {
            writer: &mut *sink.writer,
            palette: sink.palette,
        }
    }

    pub fn header(
        &mut self,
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
        let mut out = self.sink(Target::Out);
        write!(out, "{spacer}{}", out.paint(title, format_args!("> {description}")))?;
        if let Some(status) = status {
            write!(out, "{}", out.paint(state, format_args!(" {status}")))?;
        }
        writeln!(out)
    }

    pub fn emit(&mut self, target: Target, bytes: &[u8]) -> io::Result<()> {
        self.separate = true;
        self.sink(target).write_all(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::{ConsoleOutput, LogLevel, Output, Status, Target};

    fn render(console: ConsoleOutput, terminals: (bool, bool), colors: bool) -> (String, String, bool) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut output = Output::new((LogLevel::Lifecycle, console), (&mut out, &mut err), terminals, colors);
        let verbose = output.is_verbose();
        output
            .header("Task :a", Status::Failed("FAILED"), false)
            .and_then(|()| writeln!(output.sink(Target::Err), "error"))
            .and_then(|()| output.header("Task :b", Status::<&str>::Plain, true))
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
}
