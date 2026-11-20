/// A place in an ordered list of siblings, as a fractional index (see `docs/decisions.md`, operation log). Keys compare as text, so the database sorts them the same way. A key is digits from `0-9A-Za-z` and never ends in `0`, so another key always fits before, after or between two keys without moving either.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position(String);

/// The middle digit, so a first key leaves room on both sides.
const MIDDLE: char = 'V';
const TOP: char = 'z';

impl Position {
    /// The key of the only item in a list.
    pub fn first() -> Self {
        Position(MIDDLE.into())
    }

    /// A key that sorts after this one.
    pub fn after(&self) -> Self {
        // Raise the first digit with room and drop the rest. A key of only top digits grows by a middle digit.
        let mut key = String::new();
        for digit in self.0.chars() {
            if digit < TOP {
                key.push(next_digit(digit));
                return Position(key);
            }
            key.push(digit);
        }
        key.push(MIDDLE);
        Position(key)
    }

    /// `None` unless `key` is a well-formed key.
    pub fn parse(key: &str) -> Option<Self> {
        let well_formed = key.bytes().all(|b| b.is_ascii_alphanumeric()) && !key.ends_with('0');
        (!key.is_empty() && well_formed).then(|| Position(key.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The digit after `digit`, which is below [`TOP`].
fn next_digit(digit: char) -> char {
    match digit {
        '9' => 'A',
        'Z' => 'a',
        _ => char::from_u32(u32::from(digit) + 1).unwrap_or(TOP),
    }
}
