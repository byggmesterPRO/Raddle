use std::{
    fmt,
    io::{self, Write},
};

use super::{
    logging::{ConsoleOutput, LogLevel},
    style::{Painted, Style},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Out,
    Err,
}

pub struct Sink<'s> {
    writer: &'s mut dyn Write,
    colored: bool,
}

impl Sink<'_> {
    #[must_use]
    pub const fn paint<T>(&self, style: Style, text: T) -> Painted<T> {
        style.paint(text, self.colored)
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
    out: Sink<'w>,
    err: Option<Sink<'w>>,
}

impl<'w> Output<'w> {
    pub fn new(
        (level, console): (LogLevel, ConsoleOutput),
        (out, err): (&'w mut dyn Write, &'w mut dyn Write),
        terminals: (bool, bool),
    ) -> Self {
        let mut output = Self {
            level,
            verbose: true,
            separate: false,
            terminals,
            out: Sink {
                writer: out,
                colored: false,
            },
            err: (!(terminals.0 && terminals.1)).then_some(Sink {
                writer: err,
                colored: false,
            }),
        };
        output.configure(level, console);
        output
    }

    pub fn configure(&mut self, level: LogLevel, console: ConsoleOutput) {
        let ((out, err), verbose) = match console {
            ConsoleOutput::Plain => ((false, false), true),
            ConsoleOutput::Auto => (self.terminals, !(self.terminals.0 || self.terminals.1)),
            ConsoleOutput::Colored | ConsoleOutput::Verbose => ((true, true), true),
            ConsoleOutput::Rich => ((true, true), false),
        };
        self.level = level;
        self.verbose = verbose;
        self.out.colored = out;
        if let Some(sink) = &mut self.err {
            sink.colored = err;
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
            colored: sink.colored,
        }
    }

    pub fn header(
        &mut self,
        description: impl fmt::Display,
        status: Option<impl fmt::Display>,
        failed: bool,
        content: bool,
    ) -> io::Result<()> {
        let spacer = if self.separate || content { "\n" } else { "" };
        self.separate = content;
        let (title, state) = if failed {
            (Style::FailureHeader, Style::Failure)
        } else {
            (Style::Header, Style::Info)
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

    use super::{ConsoleOutput, LogLevel, Output, Target};

    fn render(console: ConsoleOutput, terminals: (bool, bool)) -> (String, String, bool) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut output = Output::new((LogLevel::Lifecycle, console), (&mut out, &mut err), terminals);
        let verbose = output.is_verbose();
        output
            .header("Task :a", Some("FAILED"), true, false)
            .and_then(|()| writeln!(output.sink(Target::Err), "error"))
            .and_then(|()| output.header("Task :b", None::<&str>, false, true))
            .expect("output is writable");
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        (text(out), text(err), verbose)
    }

    #[test]
    fn console_modes_follow_gradles_console_configuration() {
        let plain = render(ConsoleOutput::Plain, (false, false));
        let auto = render(ConsoleOutput::Auto, (false, false));
        let merged = render(ConsoleOutput::Plain, (true, true));
        let rich = render(ConsoleOutput::Rich, (false, false));
        let terminal = render(ConsoleOutput::Auto, (true, false));
        assert_eq!(plain, auto);
        assert_eq!(plain, ("> Task :a FAILED\n\n> Task :b\n".to_owned(), "error\n".to_owned(), true));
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
    }
}
