use std::cmp::Ordering;

use super::config::{QUALIFIER_SEPARATORS, VERSION_SEPARATORS};

#[must_use]
pub fn major_version(text: &str) -> Option<u32> {
    let end = text
        .find(|character: char| !character.is_ascii_digit() && character != '.')
        .unwrap_or(text.len());
    let mut numbers = text[..end].trim_end_matches('.').split('.').map(|part| {
        part.parse::<i32>()
            .ok()
            .filter(|_| part.len() == 1 || !part.starts_with('0'))
            .and_then(|number| u32::try_from(number).ok())
    });
    let first = numbers.next().flatten().filter(|&first| first > 0)?;
    let second = numbers.next();
    if numbers.any(|number| number.is_none()) {
        return None;
    }
    match (first, second) {
        (_, None) => Some(first),
        (1, Some(minor)) => minor.filter(|&minor| minor > 0),
        (_, Some(minor)) => minor.map(|_| first),
    }
}

#[derive(Debug, Eq)]
pub(crate) struct Version<'a> {
    numbers: [u32; 4],
    qualifier: Option<&'a str>,
}

impl<'a> Version<'a> {
    const UNKNOWN: Self = Self {
        numbers: [0; 4],
        qualifier: None,
    };

    pub(crate) fn parse(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let digits = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        let number = |from: usize, to: usize| text[from..to].parse().unwrap_or(u32::MAX);
        let mut end = digits(0);
        if end == 0 {
            return Self::UNKNOWN;
        }
        let mut numbers = [number(0, end), 0, 0, 0];
        for (index, separators) in VERSION_SEPARATORS.iter().enumerate() {
            let start = end + 1;
            if !bytes.get(end).is_some_and(|byte| separators.contains(byte))
                || !bytes.get(start).is_some_and(u8::is_ascii_digit)
            {
                break;
            }
            end = start + digits(start);
            numbers[index + 1] = number(start, end);
        }
        match bytes.get(end) {
            None => Self {
                numbers,
                qualifier: None,
            },
            Some(separator) if QUALIFIER_SEPARATORS.contains(separator) && end + 1 < bytes.len() => Self {
                numbers,
                qualifier: Some(&text[end + 1..]),
            },
            Some(_) => Self::UNKNOWN,
        }
    }
}

impl Ord for Version<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers
            .cmp(&other.numbers)
            .then_with(|| match (self.qualifier, other.qualifier) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(left), Some(right)) => left
                    .chars()
                    .flat_map(char::to_lowercase)
                    .cmp(right.chars().flat_map(char::to_lowercase)),
            })
    }
}

impl PartialOrd for Version<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
