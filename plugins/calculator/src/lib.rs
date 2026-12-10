//! Bounded, local floating-point arithmetic; no shell, I/O or eval engine.
use oml_plugin_sdk::settings::{Value, Values};

pub const MAX_EXPRESSION_BYTES: usize = 1024;
const MAX_DEPTH: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angle {
    Degrees,
    Radians,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Automatic,
    Decimal,
    Scientific,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    precision: usize,
    angle: Angle,
    format: Format,
}

impl Default for Options {
    fn default() -> Self {
        Self { precision: 8, angle: Angle::Degrees, format: Format::Automatic }
    }
}

impl Options {
    pub fn from_settings(values: &Values) -> Result<Self, &'static str> {
        let mut options = Self::default();
        for (key, value) in values {
            match (key.as_str(), value) {
                // The host consumes this preference for query routing. It does
                // not change the arithmetic or explicit query behaviour.
                ("automatic", Value::Boolean(_)) => {},
                ("precision", Value::Integer(n)) if (1..=15).contains(n) => {
                    options.precision = *n as usize;
                }
                ("angle", Value::Text(s)) if s == "degrees" => options.angle = Angle::Degrees,
                ("angle", Value::Text(s)) if s == "radians" => options.angle = Angle::Radians,
                ("format", Value::Text(s)) if s == "automatic" => options.format = Format::Automatic,
                ("format", Value::Text(s)) if s == "decimal" => options.format = Format::Decimal,
                ("format", Value::Text(s)) if s == "scientific" => options.format = Format::Scientific,
                _ => return Err("Invalid calculator setting"),
            }
        }
        Ok(options)
    }
}

pub fn evaluate(expression: &str, options: Options) -> Result<String, &'static str> {
    if expression.len() > MAX_EXPRESSION_BYTES {
        return Err("Expression exceeds 1024 bytes");
    }
    let normalized = expression.replace('×', "*").replace('÷', "/").replace('−', "-").replace('π', "pi");
    let mut parser = Parser { input: normalized.as_bytes(), pos: 0, angle: options.angle };
    let value = parser.expression(0, 0)?;
    if parser.peek().is_some() {
        return Err("Unexpected trailing input");
    }
    Ok(format_value(value, options))
}

fn finite(value: f64) -> Result<f64, &'static str> {
    if value.is_finite() { Ok(value) } else { Err("Result is outside the finite numeric range") }
}

fn trim_fraction(value: &str) -> &str {
    if value.contains('.') { value.trim_end_matches('0').trim_end_matches('.') } else { value }
}

fn format_value(value: f64, options: Options) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    let precision = options.precision;
    let scientific = match options.format {
        Format::Scientific => true,
        Format::Decimal => false,
        Format::Automatic => value != 0.0 && (value.abs() >= 1e12 || value.abs() < 10_f64.powi(-(precision as i32))),
    };
    if scientific {
        let rendered = format!("{value:.precision$e}");
        if let Some((mantissa, exponent)) = rendered.split_once('e') {
            return format!("{}e{exponent}", trim_fraction(mantissa));
        }
        return rendered;
    }
    let rendered = format!("{value:.precision$}");
    let trimmed = trim_fraction(&rendered);
    if trimmed == "-0" { "0".into() } else { trimmed.into() }
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
    angle: Angle,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.input.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
            self.pos += 1;
        }
        self.input.get(self.pos).copied()
    }

    fn take(&mut self, token: u8) -> bool {
        if self.peek() == Some(token) { self.pos += 1; true } else { false }
    }

    fn expression(&mut self, min: u8, depth: usize) -> Result<f64, &'static str> {
        if depth >= MAX_DEPTH { return Err("Expression nesting limit exceeded"); }
        let mut lhs = match self.peek() {
            Some(b'+') => { self.pos += 1; self.expression(5, depth + 1)? }
            Some(b'-') => { self.pos += 1; -self.expression(5, depth + 1)? }
            Some(b'(') => {
                self.pos += 1;
                let value = self.expression(0, depth + 1)?;
                if !self.take(b')') { return Err("Expected closing parenthesis"); }
                value
            }
            Some(b'0'..=b'9' | b'.') => self.number()?,
            Some(b'a'..=b'z' | b'A'..=b'Z') => self.identifier(depth)?,
            _ => return Err("Expected a number, constant or function"),
        };
        while let Some(op) = self.peek() {
            let (left, right) = match op {
                b'+' | b'-' => (1, 2),
                b'*' | b'/' | b'%' => (3, 4),
                b'^' => (6, 6), // right associative; binds tighter than unary minus
                _ => break,
            };
            if left < min { break; }
            self.pos += 1;
            let rhs = self.expression(right, depth + 1)?;
            lhs = finite(match op {
                b'+' => lhs + rhs,
                b'-' => lhs - rhs,
                b'*' => lhs * rhs,
                b'/' | b'%' if rhs == 0.0 => return Err("Division by zero"),
                b'/' => lhs / rhs,
                b'%' => lhs % rhs,
                b'^' => lhs.powf(rhs),
                _ => unreachable!(),
            })?;
        }
        finite(lhs)
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while self.input.get(self.pos).is_some_and(u8::is_ascii_digit) { self.pos += 1; }
        self.pos - start
    }

    fn number(&mut self) -> Result<f64, &'static str> {
        let start = self.pos;
        let mut count = self.digits();
        if self.input.get(self.pos) == Some(&b'.') { self.pos += 1; count += self.digits(); }
        if count == 0 { return Err("Invalid number"); }
        if matches!(self.input.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.input.get(self.pos), Some(b'+' | b'-')) { self.pos += 1; }
            if self.digits() == 0 { return Err("Invalid exponent"); }
        }
        let number = std::str::from_utf8(&self.input[start..self.pos]).map_err(|_| "Invalid number")?;
        finite(number.parse().map_err(|_| "Invalid number")?)
    }

    fn identifier(&mut self, depth: usize) -> Result<f64, &'static str> {
        let start = self.pos;
        while self.input.get(self.pos).is_some_and(u8::is_ascii_alphabetic) { self.pos += 1; }
        let name = std::str::from_utf8(&self.input[start..self.pos]).map_err(|_| "Invalid identifier")?.to_ascii_lowercase();
        match name.as_str() {
            "pi" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            _ => {}
        }
        if !self.take(b'(') { return Err("Expected function argument in parentheses"); }
        let arg = self.expression(0, depth + 1)?;
        if !self.take(b')') { return Err("Expected closing parenthesis"); }
        let radians = match self.angle { Angle::Degrees => arg.to_radians(), Angle::Radians => arg };
        finite(match name.as_str() {
            "sqrt" => arg.sqrt(),
            "abs" => arg.abs(),
            "sin" => radians.sin(),
            "cos" => radians.cos(),
            "tan" => radians.tan(),
            "ln" => arg.ln(),
            "log" => arg.log10(),
            "exp" => arg.exp(),
            "floor" => arg.floor(),
            "ceil" => arg.ceil(),
            "round" => arg.round(),
            _ => return Err("Unknown function"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(s: &str) -> String { evaluate(s, Options::default()).unwrap() }

    #[test]
    fn precedence_and_associativity() {
        for (input, expected) in [("2+3*4", "14"), ("(2+3)*4", "20"), ("2^3^2", "512"), ("-2^2", "-4"), ("(-2)^2", "4"), ("2^-2", "0.25"), ("8/4/2", "1"), ("10%3", "1"), ("128 × 32", "4096"), ("8÷2−1", "3"), ("1e3+.5", "1000.5")] {
            assert_eq!(calc(input), expected, "{input}");
        }
    }

    #[test]
    fn functions_and_angles() {
        assert_eq!(calc("sin(30)"), "0.5");
        assert_eq!(calc("sqrt(144)+abs(-5)"), "17");
        assert_eq!(calc("log(1000)"), "3");
        assert_eq!(calc("ln(e)"), "1");
        assert_eq!(evaluate("sin(π/2)", Options { angle: Angle::Radians, ..Options::default() }).unwrap(), "1");
    }

    #[test]
    fn formatting_and_settings() {
        let options = Options::from_settings(&Values::from([("precision".into(), Value::Integer(3))])).unwrap();
        assert_eq!(evaluate("1/3", options).unwrap(), "0.333");
        assert_eq!(calc("1e-10"), "1e-10");
        assert_eq!(calc("1e12"), "1e12");
        assert_eq!(evaluate("42", Options { format: Format::Scientific, ..options }).unwrap(), "4.2e1");
        assert_eq!(evaluate("-0.00001", Options { format: Format::Decimal, ..options }).unwrap(), "0");
        assert!(Options::from_settings(&Values::from([("precision".into(), Value::Integer(16))])).is_err());
        assert!(Options::from_settings(&Values::from([("unknown".into(), Value::Boolean(true))])).is_err());
        for automatic in [true, false] {
            let options = Options::from_settings(&Values::from([("automatic".into(), Value::Boolean(automatic))])).unwrap();
            assert_eq!(evaluate("2+2", options).unwrap(), "4");
        }
    }

    #[test]
    fn rejects_invalid_and_unbounded_input() {
        for input in ["", "1/0", "1%0", "sqrt(-1)", "ln(0)", "1e999", "1+", "(1", "2 3", "1e", ".", "2pi", "unknown(2)", "1;echo hi", "1+😀"] {
            assert!(evaluate(input, Options::default()).is_err(), "{input}");
        }
        assert!(evaluate(&"(".repeat(60), Options::default()).is_err());
        assert!(evaluate(&"1".repeat(1025), Options::default()).is_err());
        assert!(evaluate(&"-".repeat(90), Options::default()).is_err());
    }
}
