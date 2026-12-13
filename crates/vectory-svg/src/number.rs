//! Number, length, and angle scanning shared by the path, transform, and
//! attribute parsers.
//!
//! All scanners work on bytes and report byte offsets into the scanned text, so
//! that callers can surface precise error positions. The accepted grammar is the
//! SVG `number` production:
//!
//! ```text
//! sign? ( digit+ ( "." digit* )? | "." digit+ ) ( ( "e" | "E" ) sign? digit+ )?
//! ```
//!
//! which admits leading signs, leading dots, trailing dots, and exponents. Only
//! ASCII digits are accepted; a non-ASCII byte is an error, never a panic.

use std::fmt;

/// Reason a number could not be scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberError {
    /// No digit was found where a number was expected.
    Missing,
    /// An exponent marker was not followed by any digit.
    ExponentWithoutDigits,
    /// The value overflows the finite `f64` range, as `1e999` does.
    OutOfRange,
    /// A length carried a unit this crate does not know.
    UnknownUnit,
}

/// Result of a scan: the value and the offset just past it.
pub(crate) type Scanned<T> = Result<(T, usize), (NumberError, usize)>;

/// A unit from the CSS length grammar that SVG accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// No unit, which SVG defines as user units.
    None,
    /// `em`, relative to the current font size.
    Em,
    /// `ex`, relative to the current font x-height.
    Ex,
    /// `px`, which SVG defines as equal to user units.
    Px,
    /// `in`, one inch.
    In,
    /// `cm`, one centimetre.
    Cm,
    /// `mm`, one millimetre.
    Mm,
    /// `pt`, one point.
    Pt,
    /// `pc`, one pica.
    Pc,
    /// `%`, relative to a reference the consumer supplies.
    Percent,
}

impl Unit {
    /// The unit's serialization, empty for [`Unit::None`].
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Em => "em",
            Self::Ex => "ex",
            Self::Px => "px",
            Self::In => "in",
            Self::Cm => "cm",
            Self::Mm => "mm",
            Self::Pt => "pt",
            Self::Pc => "pc",
            Self::Percent => "%",
        }
    }

    /// Looks a unit up by its serialization, returning [`Unit::None`] for the
    /// empty string.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "" => Some(Self::None),
            "em" => Some(Self::Em),
            "ex" => Some(Self::Ex),
            "px" => Some(Self::Px),
            "in" => Some(Self::In),
            "cm" => Some(Self::Cm),
            "mm" => Some(Self::Mm),
            "pt" => Some(Self::Pt),
            "pc" => Some(Self::Pc),
            "%" => Some(Self::Percent),
            _ => None,
        }
    }

    /// How many user units one of this unit occupies, if that is a fixed number.
    ///
    /// Absolute units use the CSS reference pixel of 96 dots per inch. Font
    /// relative and percentage units have no fixed scale and yield `None`.
    pub fn user_units(self) -> Option<f64> {
        match self {
            Self::None | Self::Px => Some(1.0),
            Self::In => Some(96.0),
            Self::Cm => Some(96.0 / 2.54),
            Self::Mm => Some(96.0 / 25.4),
            Self::Pt => Some(96.0 / 72.0),
            Self::Pc => Some(16.0),
            Self::Em | Self::Ex | Self::Percent => None,
        }
    }
}

/// A number with an optional unit, as written in a length-valued attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    /// The numeric part.
    pub value: f64,
    /// The unit, [`Unit::None`] when none was written.
    pub unit: Unit,
}

impl Length {
    /// A length in user units.
    pub const fn user_units(value: f64) -> Self {
        Self {
            value,
            unit: Unit::None,
        }
    }

    /// A length carrying an explicit unit.
    pub const fn new(value: f64, unit: Unit) -> Self {
        Self { value, unit }
    }
}

impl Default for Length {
    fn default() -> Self {
        Self::user_units(0.0)
    }
}

impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", format_number(self.value), self.unit.as_str())
    }
}

/// Formats a number as canonical SVG text.
///
/// The rule is Rust's shortest round-trip decimal formatting (`{}` on `f64`),
/// which never uses exponent notation: a parsed `1e3` is written as `1000`, and
/// a value round-trips through `parse` exactly. Non-finite values and negative
/// zero are both written as `0`, because SVG has no textual form for either and
/// `-0` would otherwise differ from `0` while denoting the same coordinate.
pub fn format_number(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        "0".to_string()
    } else {
        value.to_string()
    }
}

/// Returns `true` for the five characters XML and SVG treat as whitespace.
pub(crate) fn is_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0C)
}

/// Returns `true` when the byte is an ASCII digit.
pub(crate) fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

/// Skips XML whitespace and returns the new offset.
pub(crate) fn skip_whitespace(bytes: &[u8], start: usize) -> usize {
    let mut position = start;
    while position < bytes.len() && is_whitespace(bytes[position]) {
        position += 1;
    }
    position
}

/// Skips the SVG `comma-wsp` separator: whitespace, at most one comma, then
/// whitespace.
///
/// The separator is optional where the grammar writes `comma-wsp?`, so a
/// position that holds neither whitespace nor a comma is returned unchanged. A
/// second comma is not consumed, which keeps `1,,2` an error as the grammar
/// requires.
pub(crate) fn skip_separator(bytes: &[u8], start: usize) -> usize {
    let mut position = skip_whitespace(bytes, start);
    if position < bytes.len() && bytes[position] == b',' {
        position = skip_whitespace(bytes, position + 1);
    }
    position
}

/// Scans an SVG `number` starting at `start`.
pub(crate) fn number(bytes: &[u8], start: usize) -> Scanned<f64> {
    scan_number(bytes, start, true)
}

/// Scans a number, optionally reading an exponent.
///
/// Reading no exponent is what a length needs when its unit begins with `e`, as
/// `em` and `ex` do: `2em` is a two-unit length and not a malformed two times
/// ten to the `m`.
fn scan_number(bytes: &[u8], start: usize, exponents: bool) -> Scanned<f64> {
    let mut position = start;
    if position < bytes.len() && (bytes[position] == b'+' || bytes[position] == b'-') {
        position += 1;
    }
    let mut integer_digits = 0;
    while position < bytes.len() && is_digit(bytes[position]) {
        position += 1;
        integer_digits += 1;
    }
    let mut fraction_digits = 0;
    if position < bytes.len() && bytes[position] == b'.' {
        position += 1;
        while position < bytes.len() && is_digit(bytes[position]) {
            position += 1;
            fraction_digits += 1;
        }
    }
    if integer_digits + fraction_digits == 0 {
        return Err((NumberError::Missing, start));
    }
    if exponents && position < bytes.len() && bytes[position].eq_ignore_ascii_case(&b'e') {
        let marker = position;
        let mut exponent = position + 1;
        if exponent < bytes.len() && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
            exponent += 1;
        }
        let digits_start = exponent;
        while exponent < bytes.len() && is_digit(bytes[exponent]) {
            exponent += 1;
        }
        if exponent == digits_start {
            return Err((NumberError::ExponentWithoutDigits, marker));
        }
        position = exponent;
    }
    let text = match std::str::from_utf8(&bytes[start..position]) {
        Ok(text) => text,
        Err(_) => return Err((NumberError::Missing, start)),
    };
    let value = match text.parse::<f64>() {
        Ok(value) => value,
        Err(_) => return Err((NumberError::Missing, start)),
    };
    if !value.is_finite() {
        return Err((NumberError::OutOfRange, start));
    }
    Ok((value, position))
}

/// Scans a length: an SVG `number` followed by an optional unit.
pub(crate) fn length(bytes: &[u8], start: usize) -> Scanned<Length> {
    let (value, position) = match scan_number(bytes, start, true) {
        Ok(scanned) => scanned,
        Err((NumberError::ExponentWithoutDigits, _)) => scan_number(bytes, start, false)?,
        Err(error) => return Err(error),
    };
    if position < bytes.len() && bytes[position] == b'%' {
        return Ok((Length::new(value, Unit::Percent), position + 1));
    }
    let mut end = position;
    while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end == position {
        return Ok((Length::user_units(value), position));
    }
    let name = match std::str::from_utf8(&bytes[position..end]) {
        Ok(name) => name,
        Err(_) => return Err((NumberError::UnknownUnit, position)),
    };
    match Unit::from_name(name) {
        Some(unit) => Ok((Length::new(value, unit), end)),
        None => Err((NumberError::UnknownUnit, position)),
    }
}

/// Parses a whole text as one length, requiring nothing but whitespace to
/// follow it.
pub fn parse_length(text: &str) -> Option<Length> {
    let bytes = text.as_bytes();
    match length(bytes, 0) {
        Ok((value, position)) if bytes[position..].iter().all(|byte| is_whitespace(*byte)) => {
            Some(value)
        }
        _ => None,
    }
}

/// Scans an angle and returns it in degrees.
///
/// A bare number is degrees, as SVG 1.1 defines it. The `deg`, `grad`, and
/// `rad` suffixes of the SVG 2 `<angle>` type are also accepted and converted.
pub(crate) fn angle(bytes: &[u8], start: usize) -> Scanned<f64> {
    let (value, position) = number(bytes, start)?;
    let mut end = position;
    while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end == position {
        return Ok((value, position));
    }
    let degrees = match &bytes[position..end] {
        b"deg" => value,
        b"grad" => value * 0.9,
        b"rad" => value.to_degrees(),
        _ => return Err((NumberError::UnknownUnit, position)),
    };
    Ok((degrees, end))
}
