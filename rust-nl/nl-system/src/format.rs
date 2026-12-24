//! The number and text formats of C's `printf`.

/// Keeps a damaged format string from asking for an endless field.
const LONGEST_FIELD: usize = 512;
const DEFAULT_PRECISION: usize = 6;

/// What stands between the `%` and the letter of a conversion.
#[derive(Default)]
pub struct Field {
    left: bool,
    plus: bool,
    space: bool,
    alternate: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
}

impl Field {
    /// Takes the next character, or returns false if it is not part of the
    /// field.
    pub fn accept(&mut self, character: u8) -> bool {
        match character {
            b'.' => self.precision = Some(0),
            b'0'..=b'9' => self.add_digit(character - b'0'),
            b'-' => self.left = true,
            b'+' => self.plus = true,
            b' ' => self.space = true,
            b'#' => self.alternate = true,
            _ => return false,
        }
        true
    }

    /// Takes the argument that stands for a `*`.
    pub fn accept_argument(&mut self, value: i32) {
        let size = (value.unsigned_abs() as usize).min(LONGEST_FIELD);
        if self.precision.is_some() {
            self.precision = (value >= 0).then_some(size);
        } else {
            self.left |= value < 0;
            self.width = size;
        }
    }

    fn add_digit(&mut self, digit: u8) {
        if digit == 0 && self.width == 0 && self.precision.is_none() {
            self.zero = true;
            return;
        }
        let number = self.precision.as_mut().unwrap_or(&mut self.width);
        *number = (*number * 10 + usize::from(digit)).min(LONGEST_FIELD);
    }

    pub fn text(&self, text: &[u8]) -> Vec<u8> {
        let length = self.precision.unwrap_or(text.len()).min(text.len());
        self.pad("", &text[..length], false)
    }

    pub fn character(&self, character: u8) -> Vec<u8> {
        self.pad("", &[character], false)
    }

    pub fn signed(&self, value: i64) -> Vec<u8> {
        self.integer(self.sign(value < 0), value.unsigned_abs().to_string())
    }

    /// `kind` is the letter of the conversion.
    pub fn unsigned(&self, kind: u8, value: u64) -> Vec<u8> {
        let marked = self.alternate && value != 0;
        match kind {
            b'x' | b'p' => self.integer(if marked { "0x" } else { "" }, format!("{value:x}")),
            b'X' => self.integer(if marked { "0X" } else { "" }, format!("{value:X}")),
            b'o' => self.integer(if marked { "0" } else { "" }, format!("{value:o}")),
            _ => self.integer("", value.to_string()),
        }
    }

    /// `kind` is the letter of the conversion.
    pub fn real(&self, kind: u8, value: f64) -> Vec<u8> {
        let sign = self.sign(value.is_sign_negative());
        let size = value.abs();
        if !size.is_finite() {
            let name = if size.is_nan() { "nan" } else { "inf" };
            return self.pad(sign, name.as_bytes(), false);
        }
        let precision = self.precision.unwrap_or(DEFAULT_PRECISION);
        let mut digits = match kind.to_ascii_lowercase() {
            b'e' => scientific(size, precision),
            b'g' => self.shortest(size, precision.max(1)),
            _ => format!("{size:.precision$}"),
        };
        if kind.is_ascii_uppercase() {
            digits.make_ascii_uppercase();
        }
        self.pad(sign, digits.as_bytes(), self.zero)
    }

    fn shortest(&self, size: f64, digits: usize) -> String {
        let rounded = format!("{size:.*e}", digits - 1);
        let exponent = split_exponent(&rounded).1;
        let is_plain = (-4..digits as i32).contains(&exponent);
        let text = if is_plain {
            format!("{size:.*}", (digits as i32 - 1 - exponent) as usize)
        } else {
            scientific(size, digits - 1)
        };
        if self.alternate {
            return text;
        }
        let (number, power) = text.split_at(text.find('e').unwrap_or(text.len()));
        if number.contains('.') {
            let number = number.trim_end_matches('0').trim_end_matches('.');
            format!("{number}{power}")
        } else {
            text
        }
    }

    fn sign(&self, is_negative: bool) -> &'static str {
        match (is_negative, self.plus, self.space) {
            (true, _, _) => "-",
            (_, true, _) => "+",
            (_, _, true) => " ",
            _ => "",
        }
    }

    fn integer(&self, prefix: &str, digits: String) -> Vec<u8> {
        let digits = match self.precision {
            Some(0) if digits == "0" => String::new(),
            Some(least) => format!("{digits:0>least$}"),
            None => digits,
        };
        self.pad(
            prefix,
            digits.as_bytes(),
            self.zero && self.precision.is_none(),
        )
    }

    fn pad(&self, prefix: &str, text: &[u8], with_zeros: bool) -> Vec<u8> {
        let missing = self.width.saturating_sub(prefix.len() + text.len());
        let mut field = Vec::with_capacity(prefix.len() + text.len() + missing);
        if !self.left && !with_zeros {
            field.resize(missing, b' ');
        }
        field.extend_from_slice(prefix.as_bytes());
        if !self.left && with_zeros {
            field.resize(field.len() + missing, b'0');
        }
        field.extend_from_slice(text);
        if self.left {
            field.resize(field.len() + missing, b' ');
        }
        field
    }
}

fn scientific(size: f64, precision: usize) -> String {
    let text = format!("{size:.precision$e}");
    let (number, exponent) = split_exponent(&text);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{number}e{sign}{:02}", exponent.abs())
}

fn split_exponent(text: &str) -> (&str, i32) {
    let (number, exponent) = text.split_once('e').unwrap_or((text, "0"));
    (number, exponent.parse().unwrap_or(0))
}
