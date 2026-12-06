//! What a shop types into a length field, read exactly (see `docs/decisions.md`, lengths are typed as napkin math).

use std::iter::Peekable;
use std::str::Chars;

use super::{Length, NM_PER_INCH, NM_PER_MM};

const TOO_LARGE: &str = "Too large";
/// Longer unknown words stay out of the hint, so it fits beside the field.
const MAX_ECHOED_WORD: usize = 12;

impl Length {
    /// Reads a typed length exactly: `34 1/2`, `4'6"`, `20mm + 20`, `36"/5`. An expression that starts with an operator applies to `current`: `+1/16"`, `/3`. `Err` is a short hint for the field. Zero reads as zero, since whether a field allows it is the caller's choice.
    pub fn parse(text: &str, current: Length) -> Result<Length, String> {
        let length = parse(text, Some(current))?;
        if length < Length::ZERO {
            return Err("Lengths can't be negative".into());
        }
        Ok(length)
    }

    /// Reads an absolute coordinate in the same units and expressions as a length.
    /// A leading sign is relative to the origin, and a negative result is allowed.
    pub fn parse_coordinate(text: &str) -> Result<Length, String> {
        parse(text, None)
    }
}

fn parse(text: &str, current: Option<Length>) -> Result<Length, String> {
    let tokens = lex(text)?;
    let left = match tokens.first().map(|t| t.kind) {
        None => return Err("Type a length".into()),
        Some(Kind::Op(Op::Add | Op::Sub)) => Some(current.unwrap_or(Length::ZERO)),
        Some(Kind::Op(_) | Kind::Slash) => current,
        Some(_) => None,
    }
    .map(|length| Value::Length(Ratio::int(length.nm().into())));
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        units: Vec::new(),
    };
    let (lengths, counts) = parser.sum(left)?;
    if parser.peek_kind().is_some() {
        return Err("Missing an operator".into());
    }
    let unit = match parser.units.as_slice() {
        [only] => *only,
        _ => Unit::Inch,
    };
    let nm = lengths.add(counts.mul(unit.nm_per_unit())?)?.round()?;
    Ok(Length::from_nm(nm))
}

/// A bare number is a count; a number with a unit is a length in nanometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    Count(Ratio),
    Length(Ratio),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Inch,
    Foot,
    Mm,
    Cm,
    M,
}

impl Unit {
    fn from_word(word: &str) -> Option<Unit> {
        Some(match word.to_ascii_lowercase().as_str() {
            "in" | "inch" | "inches" => Unit::Inch,
            "ft" | "foot" | "feet" => Unit::Foot,
            "mm" | "millimeter" | "millimeters" | "millimetre" | "millimetres" => Unit::Mm,
            "cm" | "centimeter" | "centimeters" | "centimetre" | "centimetres" => Unit::Cm,
            "m" | "meter" | "meters" | "metre" | "metres" => Unit::M,
            _ => return None,
        })
    }

    fn nm_per_unit(self) -> Ratio {
        Ratio::int(i128::from(match self {
            Unit::Inch => NM_PER_INCH,
            Unit::Foot => 12 * NM_PER_INCH,
            Unit::Mm => NM_PER_MM,
            Unit::Cm => 10 * NM_PER_MM,
            Unit::M => 1000 * NM_PER_MM,
        }))
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    /// Each unit the expression uses, once.
    units: Vec<Unit>,
}

impl Parser<'_> {
    fn note_unit(&mut self, unit: Unit) {
        if !self.units.contains(&unit) {
            self.units.push(unit);
        }
    }

    fn at(&self, ahead: usize) -> Option<Token> {
        self.tokens.get(self.pos + ahead).copied()
    }

    fn peek_kind(&self) -> Option<Kind> {
        self.at(0).map(|t| t.kind)
    }

    /// A `-` with no space either side joins what is around it instead of subtracting: `34-1/2`, `4'-6"`.
    fn dash_joins(&self) -> bool {
        matches!(
            (self.at(0), self.at(1)),
            (
                Some(Token {
                    kind: Kind::Op(Op::Sub),
                    spaced: false
                }),
                Some(Token { spaced: false, .. })
            )
        )
    }

    /// Lengths and bare counts, added up apart since a bare count's unit is known only once the whole expression is read. `current` stands in for the number an expression starting with an operator leaves out.
    fn sum(&mut self, mut current: Option<Value>) -> Result<(Ratio, Ratio), String> {
        let (mut lengths, mut counts) = (Ratio::int(0), Ratio::int(0));
        let mut subtract = false;
        loop {
            let (total, term) = match self.product(current.take())? {
                Value::Length(v) => (&mut lengths, v),
                Value::Count(v) => (&mut counts, v),
            };
            *total = if subtract {
                total.sub(term)?
            } else {
                total.add(term)?
            };
            match self.peek_kind() {
                Some(Kind::Op(op @ (Op::Add | Op::Sub))) => {
                    self.pos += 1;
                    subtract = op == Op::Sub;
                }
                _ => return Ok((lengths, counts)),
            }
        }
    }

    fn product(&mut self, current: Option<Value>) -> Result<Value, String> {
        let mut value = match current {
            Some(value) => value,
            None => self.quantity()?,
        };
        loop {
            let op = match self.peek_kind() {
                Some(Kind::Op(op @ (Op::Mul | Op::Div))) => op,
                Some(Kind::Slash) => Op::Div,
                _ => return Ok(value),
            };
            self.pos += 1;
            value = match (op, value, self.quantity()?) {
                (Op::Mul, Value::Count(a), Value::Count(b)) => Value::Count(a.mul(b)?),
                (Op::Mul, Value::Count(a), Value::Length(b))
                | (Op::Mul, Value::Length(b), Value::Count(a)) => Value::Length(a.mul(b)?),
                (Op::Mul, Value::Length(_), Value::Length(_)) => {
                    return Err("Can't multiply two lengths".into());
                }
                (_, Value::Count(a), Value::Count(b)) => Value::Count(a.div(b)?),
                (_, Value::Length(a), Value::Count(b)) => Value::Length(a.div(b)?),
                (_, _, Value::Length(_)) => return Err("Can't divide by a length".into()),
            };
        }
    }

    /// A number and its unit, if it has one. Feet take inches straight after them: `4'6"`, `4' 6 1/2"`, `4'-6"`.
    fn quantity(&mut self) -> Result<Value, String> {
        let number = self.number()?;
        let Some(Kind::Unit(unit)) = self.peek_kind() else {
            return Ok(Value::Count(number));
        };
        self.pos += 1;
        self.note_unit(unit);
        let length = number.mul(unit.nm_per_unit())?;
        if unit != Unit::Foot {
            return Ok(Value::Length(length));
        }
        if self.dash_joins() && self.at(1).is_some_and(|t| t.kind.is_number()) {
            self.pos += 1;
        } else if !self.peek_kind().is_some_and(Kind::is_number) {
            return Ok(Value::Length(length));
        }
        let inches = self.number()?;
        if self.peek_kind() == Some(Kind::Unit(Unit::Inch)) {
            self.pos += 1;
        }
        self.note_unit(Unit::Inch);
        Ok(Value::Length(
            length.add(inches.mul(Unit::Inch.nm_per_unit())?)?,
        ))
    }

    /// A whole or decimal number, a fraction, or a mixed number: `34`, `3/4`, `34 1/2`, `34-1/2`, `34½`.
    fn number(&mut self) -> Result<Ratio, String> {
        let whole = match self.peek_kind() {
            Some(Kind::Decimal(v) | Kind::Vulgar(v)) => {
                self.pos += 1;
                return Ok(v);
            }
            Some(Kind::Whole(n)) => Ratio::int(n),
            _ => return Err("Missing a number".into()),
        };
        if let Some(fraction) = self.fraction(0)? {
            return Ok(fraction);
        }
        self.pos += 1;
        let skip = usize::from(self.dash_joins());
        if let Some(Kind::Vulgar(v)) = self.at(skip).map(|t| t.kind) {
            self.pos += skip + 1;
            return whole.add(v);
        }
        if (skip == 1 || self.at(0).is_some_and(|t| t.spaced))
            && let Some(fraction) = self.fraction(skip)?
        {
            return whole.add(fraction);
        }
        Ok(whole)
    }

    /// Whole numbers either side of a `/` with no spaces, `skip` tokens on. Reading one moves past it.
    fn fraction(&mut self, skip: usize) -> Result<Option<Ratio>, String> {
        let (
            Some(Kind::Whole(num)),
            Some(Token {
                kind: Kind::Slash,
                spaced: false,
            }),
            Some(Token {
                kind: Kind::Whole(den),
                spaced: false,
            }),
        ) = (
            self.at(skip).map(|t| t.kind),
            self.at(skip + 1),
            self.at(skip + 2),
        )
        else {
            return Ok(None);
        };
        self.pos += skip + 3;
        Ratio::new(num, den).map(Some)
    }
}

/// An exact fraction with a positive denominator. Every operation fails with a hint instead of overflowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ratio {
    num: i128,
    den: i128,
}

impl Ratio {
    fn int(n: i128) -> Ratio {
        Ratio { num: n, den: 1 }
    }

    fn new(num: i128, den: i128) -> Result<Ratio, String> {
        if den == 0 {
            return Err("Can't divide by zero".into());
        }
        let common = checked(i128::try_from(gcd(num.unsigned_abs(), den.unsigned_abs())).ok())?;
        Ok(Ratio {
            num: checked((num / common).checked_mul(den.signum()))?,
            den: checked((den / common).checked_mul(den.signum()))?,
        })
    }

    fn add(self, rhs: Ratio) -> Result<Ratio, String> {
        let num = checked(
            self.num
                .checked_mul(rhs.den)
                .zip(rhs.num.checked_mul(self.den))
                .and_then(|(a, b)| a.checked_add(b)),
        )?;
        Ratio::new(num, checked(self.den.checked_mul(rhs.den))?)
    }

    fn sub(self, rhs: Ratio) -> Result<Ratio, String> {
        self.add(Ratio {
            num: checked(rhs.num.checked_neg())?,
            den: rhs.den,
        })
    }

    fn mul(self, rhs: Ratio) -> Result<Ratio, String> {
        Ratio::new(
            checked(self.num.checked_mul(rhs.num))?,
            checked(self.den.checked_mul(rhs.den))?,
        )
    }

    fn div(self, rhs: Ratio) -> Result<Ratio, String> {
        Ratio::new(
            checked(self.num.checked_mul(rhs.den))?,
            checked(self.den.checked_mul(rhs.num))?,
        )
    }

    /// The nearest whole number, halves away from zero.
    fn round(self) -> Result<i64, String> {
        let den = self.den.unsigned_abs();
        let twice = checked(self.num.unsigned_abs().checked_mul(2))?;
        let rounded = checked(twice.checked_add(den))? / checked(den.checked_mul(2))?;
        let rounded = checked(i64::try_from(rounded).ok())?;
        Ok(if self.num < 0 { -rounded } else { rounded })
    }
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

fn checked<T>(value: Option<T>) -> Result<T, String> {
    value.ok_or_else(|| TOO_LARGE.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Token {
    kind: Kind,
    /// Whitespace comes before it, which tells `34-1/2` from `34 - 1/2`.
    spaced: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Whole(i128),
    Decimal(Ratio),
    Vulgar(Ratio),
    /// Both a fraction bar and division.
    Slash,
    Op(Op),
    Unit(Unit),
}

impl Kind {
    fn is_number(self) -> bool {
        matches!(self, Kind::Whole(_) | Kind::Decimal(_) | Kind::Vulgar(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

fn lex(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    let mut spaced = false;
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            spaced = true;
            chars.next();
            continue;
        }
        if c.is_ascii_digit() || c == '.' || c == ',' {
            let kind = lex_number(&mut chars)?;
            tokens.push(Token { kind, spaced });
        } else if c.is_alphabetic() {
            let mut word = String::new();
            while let Some(c) = chars.next_if(|c| c.is_alphabetic()) {
                word.push(c);
            }
            let (unit, times) = read_word(&word)?;
            if let Some(unit) = unit {
                tokens.push(Token {
                    kind: Kind::Unit(unit),
                    spaced,
                });
                // An abbreviation's dot, `in.` or `ft.`, unless a decimal starts there.
                let mut ahead = chars.clone();
                if ahead.next() == Some('.') && !ahead.next().is_some_and(|c| c.is_ascii_digit()) {
                    chars.next();
                }
            }
            if times {
                tokens.push(Token {
                    kind: Kind::Op(Op::Mul),
                    spaced: spaced && unit.is_none(),
                });
            }
        } else {
            chars.next();
            let kind = lex_symbol(c, &mut chars)?;
            tokens.push(Token { kind, spaced });
        }
        spaced = false;
    }
    Ok(tokens)
}

/// A unit, `x` for times, or both run together: `mm`, `x`, `mmx`.
fn read_word(word: &str) -> Result<(Option<Unit>, bool), String> {
    if let Some(unit) = Unit::from_word(word) {
        return Ok((Some(unit), false));
    }
    if word.eq_ignore_ascii_case("x") {
        return Ok((None, true));
    }
    if let Some(unit) = word.strip_suffix(['x', 'X']).and_then(Unit::from_word) {
        return Ok((Some(unit), true));
    }
    if word.chars().count() > MAX_ECHOED_WORD {
        return Err("Unknown unit".into());
    }
    Err(format!("Unknown unit `{word}`"))
}

fn lex_symbol(c: char, chars: &mut Peekable<Chars<'_>>) -> Result<Kind, String> {
    Ok(match c {
        '+' => Kind::Op(Op::Add),
        '-' | '−' => Kind::Op(Op::Sub),
        '*' | '×' => Kind::Op(Op::Mul),
        '÷' => Kind::Op(Op::Div),
        '/' => Kind::Slash,
        '"' | '”' | '″' => Kind::Unit(Unit::Inch),
        // Two single quotes are an inch mark.
        '\'' | '’' | '′' => match chars.next_if(|c| matches!(c, '\'' | '’' | '′')) {
            Some(_) => Kind::Unit(Unit::Inch),
            None => Kind::Unit(Unit::Foot),
        },
        _ => Kind::Vulgar(vulgar(c).ok_or_else(|| format!("Can't read `{c}`"))?),
    })
}

fn vulgar(c: char) -> Option<Ratio> {
    let (num, den) = match c {
        '½' => (1, 2),
        '⅓' => (1, 3),
        '⅔' => (2, 3),
        '¼' => (1, 4),
        '¾' => (3, 4),
        '⅕' => (1, 5),
        '⅖' => (2, 5),
        '⅗' => (3, 5),
        '⅘' => (4, 5),
        '⅙' => (1, 6),
        '⅚' => (5, 6),
        '⅐' => (1, 7),
        '⅛' => (1, 8),
        '⅜' => (3, 8),
        '⅝' => (5, 8),
        '⅞' => (7, 8),
        '⅑' => (1, 9),
        '⅒' => (1, 10),
        _ => return None,
    };
    Some(Ratio { num, den })
}

/// Digits with at most one `.` or `,` as the decimal separator.
fn lex_number(chars: &mut Peekable<Chars<'_>>) -> Result<Kind, String> {
    let (mut num, mut den, mut separator, mut digits) = (0i128, 1i128, None, 0);
    while let Some(&c) = chars.peek() {
        if let Some(digit) = c.to_digit(10) {
            digits += 1;
            num = checked(
                num.checked_mul(10)
                    .and_then(|n| n.checked_add(i128::from(digit))),
            )?;
            if separator.is_some() {
                den = checked(den.checked_mul(10))?;
            }
        } else if (c == '.' || c == ',') && separator.is_none() {
            separator = Some(c);
        } else {
            break;
        }
        chars.next();
    }
    match separator {
        Some(c) if digits == 0 => Err(format!("Can't read `{c}`")),
        Some(_) => Ratio::new(num, den).map(Kind::Decimal),
        None => Ok(Kind::Whole(num)),
    }
}

#[cfg(test)]
mod tests {
    use std::hash::{BuildHasher, RandomState};

    use crate::Length;

    fn parse(text: &str) -> Result<Length, String> {
        Length::parse(text, Length::ZERO)
    }

    fn inches(v: f64) -> Result<Length, String> {
        Length::from_inches_f64(v).ok_or_else(|| "bad test value".to_string())
    }

    #[test]
    fn reads_whole_and_decimal_numbers_as_inches() {
        assert_eq!(parse("34"), inches(34.0));
        assert_eq!(parse("34.5"), inches(34.5));
        assert_eq!(parse("34,5"), inches(34.5));
        assert_eq!(parse(" .75 "), inches(0.75));
    }

    #[test]
    fn reads_fractions_and_mixed_numbers() {
        assert_eq!(parse("3/4"), inches(0.75));
        assert_eq!(parse("34 1/2"), inches(34.5));
        assert_eq!(parse("34-1/2"), inches(34.5));
        assert_eq!(parse("½"), inches(0.5));
        assert_eq!(parse("34½"), inches(34.5));
        assert_eq!(parse("34 ⅝"), inches(34.625));
        assert_eq!(parse("34-½"), inches(34.5));
    }

    #[test]
    fn reads_units_and_their_usual_spellings() {
        for text in [
            "34.5\"",
            "34.5 in",
            "34.5 inches",
            "34 1/2 Inch",
            "34½”",
            "34.5''",
            "34.5 in.",
        ] {
            assert_eq!(parse(text), inches(34.5), "{text}");
        }
        for text in ["2'", "2 ft", "2 ft.", "2 feet", "2 Foot", "2’"] {
            assert_eq!(parse(text), inches(24.0), "{text}");
        }
        for text in [
            "20mm",
            "20 MM",
            "20 millimetres",
            "2cm",
            "2 centimeters",
            "0,02 m",
            "0.02 metre",
        ] {
            assert_eq!(parse(text), Ok(Length::from_nm(20_000_000)), "{text}");
        }
    }

    #[test]
    fn reads_feet_and_inches() {
        assert_eq!(parse("4'6\""), inches(54.0));
        assert_eq!(parse("4' 6 1/2\""), inches(54.5));
        assert_eq!(parse("4'-6\""), inches(54.0));
        assert_eq!(parse("4ft 6in"), inches(54.0));
        assert_eq!(parse("4'6"), inches(54.0));
    }

    #[test]
    fn times_and_divide_come_before_plus_and_minus() {
        assert_eq!(parse("1 + 2 * 3"), inches(7.0));
        assert_eq!(parse("10 - 2 x 3"), inches(4.0));
        assert_eq!(parse("2 × 3/4\""), inches(1.5));
        assert_eq!(parse("3 ÷ 4 + 1/4"), inches(1.0));
        assert_eq!(parse("1/2/2"), inches(0.25));
        assert_eq!(parse("20mmx2"), Ok(Length::from_nm(40_000_000)));
        assert_eq!(parse("2ftx3"), inches(72.0));
    }

    #[test]
    fn a_dash_subtracts_unless_it_joins_without_spaces() {
        assert_eq!(parse("34 - 1/2"), inches(33.5));
        assert_eq!(parse("34-1"), inches(33.0));
        assert_eq!(parse("4' - 6\""), inches(42.0));
    }

    #[test]
    fn a_bare_number_added_takes_the_only_unit_or_inches() {
        let mm = |v: i64| Ok(Length::from_nm(v * 1_000_000));
        assert_eq!(parse("20mm + 20"), mm(40));
        assert_eq!(parse("20 + 2cm"), mm(220));
        assert_eq!(parse("20mm * 2 + 1"), mm(41));
        assert_eq!(parse("3/4\" / 3"), inches(0.25));
        assert_eq!(parse("1\" + 1 + 25.4mm"), inches(3.0));
        assert_eq!(parse("4'6 + 1"), inches(55.0));
    }

    #[test]
    fn a_leading_operator_applies_to_the_current_value() {
        let current = Length::from_nm(914_400_000);
        let apply = |text| Length::parse(text, current);
        assert_eq!(apply("+1/16\""), inches(36.0625));
        assert_eq!(apply("/3"), inches(12.0));
        assert_eq!(apply("÷ 4"), inches(9.0));
        assert_eq!(apply("x2"), inches(72.0));
        assert_eq!(apply("-1"), inches(35.0));
        assert_eq!(apply("- 20mm"), Ok(Length::from_nm(894_400_000)));
    }

    #[test]
    fn five_cabinets_typed_as_a_fifth_fill_the_total_exactly() {
        let fifth = parse("36\"/5").unwrap_or_default();
        assert_eq!(
            fifth + fifth + fifth + fifth + fifth,
            Length::from_nm(914_400_000)
        );
    }

    #[test]
    fn zero_reads_as_zero_for_the_caller_to_allow() {
        assert_eq!(parse("0"), Ok(Length::ZERO));
        assert_eq!(parse("1\" - 1\""), Ok(Length::ZERO));
    }

    #[test]
    fn text_that_is_not_a_positive_length_gets_a_short_hint() {
        for (text, hint) in [
            ("", "Type a length"),
            ("   ", "Type a length"),
            ("34 furlongs", "Unknown unit `furlongs`"),
            ("1e9", "Unknown unit `e`"),
            ("3 #", "Can't read `#`"),
            (".", "Can't read `.`"),
            (",", "Can't read `,`"),
            ("3 +", "Missing a number"),
            ("+", "Missing a number"),
            ("/", "Missing a number"),
            ("x", "Missing a number"),
            ("-", "Missing a number"),
            ("--1", "Missing a number"),
            ("×÷", "Missing a number"),
            ("/1/", "Missing a number"),
            ("1/", "Missing a number"),
            ("34-", "Missing a number"),
            ("34-1/", "Missing a number"),
            ("'", "Missing a number"),
            ("'''", "Missing a number"),
            ("inches", "Missing a number"),
            ("4'-", "Missing a number"),
            ("4' -", "Missing a number"),
            ("3 4", "Missing an operator"),
            ("1 1 1", "Missing an operator"),
            ("1..2", "Missing an operator"),
            ("½½", "Missing an operator"),
            ("4'6'", "Missing an operator"),
            ("1/0", "Can't divide by zero"),
            ("0/0", "Can't divide by zero"),
            ("1/2/0", "Can't divide by zero"),
            ("2\" / 0", "Can't divide by zero"),
            ("1\" - 2\"", "Lengths can't be negative"),
            ("2\" x 3\"", "Can't multiply two lengths"),
            ("2 / 3\"", "Can't divide by a length"),
            ("99999999999999999999999999999999999999999", "Too large"),
            ("9999999999 m", "Too large"),
        ] {
            assert_eq!(parse(text), Err(hint.to_string()), "{text}");
        }
    }

    #[test]
    fn a_long_unknown_word_keeps_the_hint_short() {
        let text = format!("34 {}", "a".repeat(5_000));
        assert_eq!(parse(&text), Err("Unknown unit".to_string()));
    }

    #[test]
    fn a_long_expression_reads_without_recursion() {
        let long = format!("{}1", "1+".repeat(9_999));
        assert_eq!(parse(&long), inches(10_000.0));
    }

    const NM_PER_32ND: i64 = 793_750;

    /// The ways a shop might type `n` 32nds of an inch, each of which must read back exactly.
    fn ways_of_typing(n: i64) -> [(&'static str, String); 8] {
        let nm = n * NM_PER_32ND;
        let (whole, rest) = (n / 32, n % 32);
        let (feet, inches) = (n / (12 * 32), n % (12 * 32));
        let decimal = format!("{whole}.{:05}", rest * 3125);
        let half = Length::from_nm(n / 2 * NM_PER_32ND);
        let other_half = Length::from_nm((n - n / 2) * NM_PER_32ND);
        [
            ("shown", Length::from_nm(nm).to_string()),
            ("decimal", format!("{decimal}in")),
            ("decimal comma", decimal.replace('.', ",")),
            ("dash", format!("{whole}-{rest}/32\"")),
            (
                "feet",
                format!("{feet}' {} {}/32\"", inches / 32, inches % 32),
            ),
            ("mm", format!("{}.{:06} mm", nm / 1_000_000, nm % 1_000_000)),
            ("sum", format!("{half} + {other_half}")),
            ("times", format!("{n} x 1/32\"")),
        ]
    }

    fn shown(read: &Result<Length, String>) -> String {
        match read {
            Ok(l) => format!("{l} ({} nm)", l.nm()),
            Err(hint) => format!("error {hint:?}"),
        }
    }

    /// One line per group with its count and first failure, so a broken rule reads at a glance however many cases it breaks.
    fn summary(header: String, failures: &[(&'static str, String)]) -> String {
        let mut out = header;
        let mut groups: Vec<&str> = Vec::new();
        for (group, first) in failures {
            if groups.contains(group) {
                continue;
            }
            groups.push(group);
            let count = failures.iter().filter(|(g, _)| g == group).count();
            out += &format!("\n  {group:<13} {count:>5} wrong, e.g. {first}");
        }
        out
    }

    #[test]
    fn every_32nd_up_to_120_inches_reads_back_however_it_is_typed() {
        let mut checked = 0;
        let mut failures = Vec::new();
        for n in 0..=120 * 32 {
            let want = Length::from_nm(n * NM_PER_32ND);
            for (way, typed) in ways_of_typing(n) {
                checked += 1;
                let read = parse(&typed);
                if read != Ok(want) {
                    let line = format!(
                        "n={n} = {want} ({} nm): typed {typed:?}, read {}",
                        want.nm(),
                        shown(&read)
                    );
                    failures.push((way, line));
                }
            }
        }
        let header = format!(
            "{} of {checked} misread, first of each way:",
            failures.len()
        );
        assert!(failures.is_empty(), "{}", summary(header, &failures));
    }

    const FUZZ_CASES: usize = 20_000;

    /// A fresh seed every run, so CI keeps reading new random text. `KALEIDOSCOPE_FUZZ_SEED=<whole number>` reruns the seed a failure names.
    fn fuzz_seed() -> u64 {
        match std::env::var("KALEIDOSCOPE_FUZZ_SEED") {
            Ok(seed) => seed.trim().parse().unwrap_or_else(|_| {
                panic!("KALEIDOSCOPE_FUZZ_SEED={seed:?} is not a whole number")
            }),
            Err(_) => RandomState::new().hash_one(()),
        }
    }

    fn rerun(seed: u64) -> String {
        format!("rerun: KALEIDOSCOPE_FUZZ_SEED={seed} cargo test -p kaleidoscope-core random_text")
    }

    /// Names the seed, case and text when reading it panics, which the panic message alone leaves out.
    struct FuzzCase<'a> {
        seed: u64,
        case: usize,
        text: &'a str,
    }

    impl Drop for FuzzCase<'_> {
        fn drop(&mut self) {
            if std::thread::panicking() {
                eprintln!(
                    "seed {}, case {}: reading {:?} panicked\n{}",
                    self.seed,
                    self.case,
                    self.text,
                    rerun(self.seed)
                );
            }
        }
    }

    #[test]
    fn random_text_reads_or_gets_a_short_hint() {
        let seed = fuzz_seed();
        let chars: Vec<char> = "0123456789 .,-+*/x×÷'\"’”½⅝−inftcmXé\u{a0}"
            .chars()
            .collect();
        // xorshift: fast, deterministic, and stuck at zero, so zero starts from one.
        let mut state = seed.max(1);
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut failures = Vec::new();
        for case in 0..FUZZ_CASES {
            let len = next() % 14;
            let text: String = (0..len)
                .map(|_| chars[(next() % chars.len() as u64) as usize])
                .collect();
            let guard = FuzzCase {
                seed,
                case,
                text: &text,
            };
            let read = parse(&text);
            drop(guard);
            let kind = match &read {
                Ok(l) if l.nm() < 0 => "negative",
                Err(hint) if hint.is_empty() || hint.chars().count() > 30 => "long hint",
                _ => continue,
            };
            failures.push((
                kind,
                format!("case {case}: typed {text:?}, read {}", shown(&read)),
            ));
        }
        let header = format!(
            "{} of {FUZZ_CASES} random texts on seed {seed} read wrong, first of each kind:",
            failures.len()
        );
        assert!(
            failures.is_empty(),
            "{}\n{}",
            summary(header, &failures),
            rerun(seed)
        );
    }
}
