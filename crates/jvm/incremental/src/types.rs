use std::iter;

pub(crate) fn descriptor(text: &str) -> impl Iterator<Item = &str> {
    text.split(';')
        .filter_map(|piece| piece.split_once('L').map(|(_, name)| name))
}

pub(crate) fn object(name: &str) -> impl Iterator<Item = &str> {
    let array = name.starts_with('[');
    descriptor(name)
        .filter(move |_| array)
        .chain(Some(name).filter(|_| !array))
}

pub(crate) fn signature(text: &str) -> impl Iterator<Item = &str> {
    let bytes = text.as_bytes();
    let mut at = 0;
    iter::from_fn(move || {
        while let Some(&byte) = bytes.get(at) {
            let start = at + 1;
            at = match byte {
                b'L' => {
                    let end = until(bytes, start, b"<.;:");
                    if bytes.get(end) != Some(&b':') {
                        at = end;
                        return text.get(start..end);
                    }
                    end + 1
                }
                b'.' => until(bytes, start, b"<.;"),
                b'T' => until(bytes, start, b";:") + 1,
                _ => start,
            };
        }
        None
    })
}

fn until(bytes: &[u8], from: usize, stops: &[u8]) -> usize {
    bytes
        .get(from..)
        .and_then(|rest| rest.iter().position(|byte| stops.contains(byte)))
        .map_or(bytes.len(), |offset| from + offset)
}
