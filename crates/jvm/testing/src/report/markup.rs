use std::{
    fmt::{self, Display},
    io::{self, Write},
};

use super::{
    config::{DOCTYPE, LINE_SEPARATOR, MARKUP_DEPTH},
    xml,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    StartTag,
    Content,
    Text,
}

pub struct Markup<W> {
    out: W,
    open: [&'static str; MARKUP_DEPTH],
    depth: usize,
    state: State,
}

impl<W: Write> Markup<W> {
    pub fn new(mut out: W) -> io::Result<Self> {
        out.write_all(DOCTYPE.as_bytes())?;
        Ok(Self {
            out,
            open: [""; MARKUP_DEPTH],
            depth: 0,
            state: State::Content,
        })
    }

    pub fn start(&mut self, name: &'static str) -> io::Result<&mut Self> {
        self.close_tag()?;
        let slot = self.open.get_mut(self.depth).ok_or_else(|| io::Error::other(name))?;
        *slot = name;
        self.depth += 1;
        self.state = State::StartTag;
        write!(self.out, "{LINE_SEPARATOR}<{name}")?;
        Ok(self)
    }

    pub fn attribute(&mut self, name: &str, value: impl Display) -> io::Result<&mut Self> {
        xml::attribute(&mut self.out, name, value)?;
        Ok(self)
    }

    pub fn text(&mut self, value: impl Display) -> io::Result<&mut Self> {
        if self.state == State::StartTag {
            self.out.write_all(b">")?;
        }
        self.state = State::Text;
        let mut escaped = Escaped {
            out: &mut self.out,
            result: Ok(()),
        };
        fmt::write(&mut escaped, format_args!("{value}")).or(escaped.result)?;
        Ok(self)
    }

    pub fn end(&mut self) -> io::Result<&mut Self> {
        self.depth -= 1;
        match self.state {
            State::StartTag => self.out.write_all(b"/>")?,
            State::Content => write!(self.out, "{LINE_SEPARATOR}</{}>", self.open[self.depth])?,
            State::Text => write!(self.out, "</{}>", self.open[self.depth])?,
        }
        if self.depth == 0 {
            self.out.write_all(LINE_SEPARATOR.as_bytes())?;
        }
        self.state = State::Content;
        Ok(self)
    }

    pub fn element(&mut self, name: &'static str, text: impl Display) -> io::Result<&mut Self> {
        self.start(name)?.text(text)?.end()
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    fn close_tag(&mut self) -> io::Result<()> {
        if self.state == State::StartTag {
            self.out.write_all(b">")?;
            self.state = State::Content;
        }
        Ok(())
    }
}

struct Escaped<'w, W> {
    out: &'w mut W,
    result: io::Result<()>,
}

impl<W: Write> fmt::Write for Escaped<'_, W> {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        self.result = part.chars().try_for_each(|character| xml::text(self.out, character));
        if self.result.is_ok() { Ok(()) } else { Err(fmt::Error) }
    }
}
