mod markup;
mod page;
mod table;

use std::{
    fmt::{self, Display, Write as _},
    fs::{self, File},
    io::{self, BufWriter, ErrorKind, Write},
    iter,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use markup::Markup;

use super::{
    config::{
        self, BASE_STYLE, MONTHS, NESTED_SEPARATOR, PACKAGE_SEPARATOR, PAGE_EXTENSION, PARENT, ROOT_PREFIX,
        SAFE_REPLACEMENT, SCRIPT, STYLE, UNSAFE_CHARACTERS, URL_SAFE,
    },
    results::{self, Case, Outcome, Output, Results, Tally},
    xml,
};

type Page<'m, W> = &'m mut Markup<W>;

#[derive(Clone, Copy)]
enum Level<'a, 'd> {
    Root,
    Class(Case<'a, 'd>),
    Test(Case<'a, 'd>),
}

#[derive(Clone, Copy)]
struct Run<'r, 'd> {
    results: &'r Results<'d>,
    task: &'r dyn Display,
    generated: SystemTime,
}

pub fn write(dir: &Path, results: &Results<'_>, task: &dyn Display, generated: SystemTime) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => fs::create_dir_all(dir)?,
    }
    let run = Run {
        results,
        task,
        generated,
    };
    let pages = iter::once(Level::Root).chain(results.classes().flat_map(|first| {
        iter::once(Level::Class(first)).chain(first.class_cases().map(Level::Test).filter(|test| test.useful()))
    }));
    pages.into_iter().try_for_each(|level| {
        let path = dir.join(level.file().to_string());
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        let mut out = Markup::new(BufWriter::new(File::create(&path)?))?;
        page::render(&mut out, level, run)?;
        out.flush()
    })?;
    [BASE_STYLE, STYLE, SCRIPT].into_iter().try_for_each(|(name, content)| {
        let path = dir.join(name);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(path, content)
    })
}

impl<'a, 'd> Level<'a, 'd> {
    fn cases(self, results: &'a Results<'d>) -> impl Iterator<Item = Case<'a, 'd>> {
        let (all, class, single) = match self {
            Self::Root => (Some(results.cases()), None, None),
            Self::Class(first) => (None, Some(first.class_cases()), None),
            Self::Test(case) => (None, None, Some(case)),
        };
        all.into_iter()
            .flatten()
            .chain(class.into_iter().flatten())
            .chain(single)
    }

    fn children(self, results: &'a Results<'d>) -> impl Iterator<Item = Self> {
        let (classes, tests) = match self {
            Self::Root => (Some(results.classes()), None),
            Self::Class(first) => (None, Some(first.class_cases())),
            Self::Test(_) => (None, None),
        };
        classes
            .into_iter()
            .flatten()
            .map(Self::Class)
            .chain(tests.into_iter().flatten().map(Self::Test))
    }

    fn tally(self, results: &'a Results<'d>) -> Tally {
        Tally::of(self.cases(results))
    }

    fn name<'r>(self, task: &'r dyn Display) -> impl Display + use<'r, 'a, 'd> {
        fmt::from_fn(move |f| match self {
            Self::Root => write!(f, "{ROOT_PREFIX}{task}"),
            Self::Class(first) => f.write_str(first.class()),
            Self::Test(case) => f.write_str(case.method()),
        })
    }

    fn display<'r>(self, task: &'r dyn Display) -> impl Display + use<'r, 'a, 'd> {
        fmt::from_fn(move |f| match self {
            Self::Root => write!(f, "{ROOT_PREFIX}{task}"),
            Self::Class(first) => f.write_str(simple(first.class())),
            Self::Test(case) => f.write_str(case.name()),
        })
    }

    fn renamed(self) -> bool {
        match self {
            Self::Root => false,
            Self::Class(first) => simple(first.class()) != first.class(),
            Self::Test(case) => case.name() != case.method(),
        }
    }

    const fn is_root(self) -> bool {
        matches!(self, Self::Root)
    }

    fn useful(self) -> bool {
        match self {
            Self::Root | Self::Class(_) => true,
            Self::Test(case) => {
                !matches!(case.outcome(), Outcome::Passed)
                    || [Output::Out, Output::Err]
                        .into_iter()
                        .any(|stream| case.output(stream).next().is_some())
            }
        }
    }

    fn file(self) -> impl Display + use<'a, 'd> {
        fmt::from_fn(move |f| match self {
            Self::Root => f.write_str("index.html"),
            Self::Class(first) => write!(f, "{}/index.html", Safe(first.class())),
            Self::Test(case) => write!(f, "{}/{}{PAGE_EXTENSION}", Safe(case.class()), Safe(case.method())),
        })
    }

    fn link(self, target: Self) -> impl Display + use<'a, 'd> {
        fmt::from_fn(move |f| match (self, target) {
            (Self::Root, Self::Class(first)) => write!(f, "{}/index.html", Url(first.class())),
            (Self::Class(_), Self::Test(case)) => write!(f, "{}{PAGE_EXTENSION}", Url(case.method())),
            (Self::Test(_), Self::Class(_)) => f.write_str("index.html"),
            (_, Self::Root) => write!(f, "{PARENT}index.html"),
            _ => f.write_str("#"),
        })
    }

    const fn prefix(self) -> &'static str {
        if self.is_root() { "" } else { PARENT }
    }
}

fn simple(class: &str) -> &str {
    class
        .rsplit([PACKAGE_SEPARATOR, NESTED_SEPARATOR])
        .next()
        .unwrap_or(class)
}

struct Safe<'t>(&'t str);

impl Display for Safe<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .chars()
            .map(safe)
            .try_for_each(|character| f.write_char(character))
    }
}

fn safe(character: char) -> char {
    if character.is_control() || UNSAFE_CHARACTERS.contains(&character) {
        SAFE_REPLACEMENT
    } else {
        character
    }
}

struct Url<'t>(&'t str);

impl Display for Url<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buffer = [0; 4];
        self.0.chars().map(safe).try_for_each(|character| {
            if character.is_ascii_alphanumeric() || URL_SAFE.contains(character) {
                f.write_char(character)
            } else {
                character
                    .encode_utf8(&mut buffer)
                    .bytes()
                    .try_for_each(|byte| write!(f, "%{byte:02X}"))
            }
        })
    }
}

fn terse(millis: u64) -> impl Display {
    fmt::from_fn(move |f| {
        if millis == 0 {
            return f.write_str("0s");
        }
        let (days, hours, minutes) = (millis / 86_400_000, millis / 3_600_000 % 24, millis / 60_000 % 60);
        let rest = millis % 60_000;
        let mut started = false;
        [(days, 'd'), (hours, 'h'), (minutes, 'm')]
            .into_iter()
            .try_for_each(|(value, unit)| {
                started |= value > 0;
                if started { write!(f, "{value}{unit}") } else { Ok(()) }
            })?;
        if started {
            let hundredths = (rest + 5) / 10;
            write!(f, "{}.{:02}s", hundredths / 100, hundredths % 100)
        } else {
            write!(f, "{}.{:03}s", rest / 1000, rest % 1000)
        }
    })
}

fn date(time: SystemTime) -> impl Display {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let shifted = days.cast_signed() + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (rest / 3600, rest % 3600 / 60, rest % 60);
    let (clock, meridiem) = (
        if hour % 12 == 0 { 12 } else { hour % 12 },
        if hour < 12 { "AM" } else { "PM" },
    );
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|index| MONTHS.get(index))
        .copied()
        .unwrap_or_default();
    fmt::from_fn(move |f| write!(f, "{name} {day}, {year}, {clock}:{minute:02}:{second:02} {meridiem}"))
}

fn tabs<W: Write, T: Display + Copy>(
    out: Page<'_, W>,
    titles: impl Iterator<Item = (T, &'static str)> + Clone,
    mut content: impl FnMut(Page<'_, W>, T) -> io::Result<()>,
) -> io::Result<()> {
    out.start("div")?
        .attribute("class", "tab-container")?
        .start("ul")?
        .attribute("class", "tabLinks")?;
    titles.clone().try_for_each(|(title, class)| {
        out.start("li")?
            .start("a")?
            .attribute("class", class)?
            .attribute("href", "#")?
            .text(title)?
            .end()?
            .end()
            .map(drop)
    })?;
    out.end()?;
    titles.into_iter().try_for_each(|(title, _)| {
        out.start("div")?.attribute("class", "tab")?.element("h2", title)?;
        content(out, title)?;
        out.end().map(drop)
    })?;
    out.end().map(drop)
}
