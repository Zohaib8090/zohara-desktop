//! The sums the start menu's search answers: `2+3*(4-1)`, `2^10`, `7 % 4`, `-2.5*4`. A small parser with no eval and no
//! program run. Limits keep it cheap: at most `MAX_LEN` characters and `MAX_DEPTH` levels of brackets or signs.
//! `%` is the remainder (the sign follows the left side), `^` is a power and binds tighter than `*`, and `-2^2` is -4.

/// The longest input that is looked at.
pub const MAX_LEN: usize = 64;
/// How deep brackets and signs may nest.
pub const MAX_DEPTH: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooLong,
    TooDeep,
    BadChar,
    Syntax,
    DivideByZero,
    NotFinite,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
    Open,
    Close,
}

/// The answer to a sum: its value as text, copied as it is shown.
///
/// `None` for anything that is not a sum with an operator in it (a lone number, `(4)`, a word) and for a sum that
/// cannot be worked out (a syntax error, a division by zero, a result too large). The search then shows nothing.
pub fn answer(input: &str) -> Option<String> {
    let (value, operators) = evaluate(input).ok()?;
    (operators > 0).then(|| format(value))
}

/// The value of `input` and how many binary operators it had. Errors say why it cannot be worked out.
pub fn evaluate(input: &str) -> Result<(f64, usize), Error> {
    if input.chars().count() > MAX_LEN {
        return Err(Error::TooLong);
    }
    let tokens = tokenize(input)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth: 0,
        operators: 0,
    };
    let value = parser.expr()?;
    if parser.at != tokens.len() {
        return Err(Error::Syntax);
    }
    if !value.is_finite() {
        return Err(Error::NotFinite);
    }
    Ok((value, parser.operators))
}

fn tokenize(input: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() => {
                chars.next();
            }
            '0'..='9' | '.' => {
                let mut text = String::new();
                while let Some(&d) = chars.peek() {
                    if !(d.is_ascii_digit() || d == '.') {
                        break;
                    }
                    text.push(d);
                    chars.next();
                }
                // "1.2.3" and "." are not numbers
                if text.matches('.').count() > 1 || !text.chars().any(|d| d.is_ascii_digit()) {
                    return Err(Error::Syntax);
                }
                let value = text.parse::<f64>().map_err(|_| Error::Syntax)?;
                tokens.push(Token::Number(value));
            }
            '+' | '-' | '*' | '/' | '^' | '%' => {
                tokens.push(Token::Op(c));
                chars.next();
            }
            '(' => {
                tokens.push(Token::Open);
                chars.next();
            }
            ')' => {
                tokens.push(Token::Close);
                chars.next();
            }
            _ => return Err(Error::BadChar),
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: u32,
    operators: usize,
}

impl Parser<'_> {
    fn peek_op(&self, ops: &[char]) -> Option<char> {
        match self.tokens.get(self.at) {
            Some(Token::Op(c)) if ops.contains(c) => Some(*c),
            _ => None,
        }
    }

    fn descend(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        Ok(())
    }

    /// Sums and differences.
    fn expr(&mut self) -> Result<f64, Error> {
        let mut value = self.term()?;
        while let Some(op) = self.peek_op(&['+', '-']) {
            self.at += 1;
            self.operators += 1;
            let right = self.term()?;
            value = if op == '+' { value + right } else { value - right };
        }
        Ok(value)
    }

    /// Products, quotients and remainders.
    fn term(&mut self) -> Result<f64, Error> {
        let mut value = self.unary()?;
        while let Some(op) = self.peek_op(&['*', '/', '%']) {
            self.at += 1;
            self.operators += 1;
            let right = self.unary()?;
            value = match op {
                '*' => value * right,
                _ if right == 0.0 => return Err(Error::DivideByZero),
                '/' => value / right,
                _ => value % right,
            };
        }
        Ok(value)
    }

    /// A sign in front of a power: `-2^2` is `-(2^2)`.
    fn unary(&mut self) -> Result<f64, Error> {
        if let Some(op) = self.peek_op(&['+', '-']) {
            self.at += 1;
            self.descend()?;
            let value = self.unary()?;
            self.depth -= 1;
            return Ok(if op == '-' { -value } else { value });
        }
        self.power()
    }

    /// A number or brackets, and a power after them (right side may carry a sign: `2^-1`).
    fn power(&mut self) -> Result<f64, Error> {
        let base = self.primary()?;
        if self.peek_op(&['^']).is_some() {
            self.at += 1;
            self.operators += 1;
            let exponent = self.unary()?;
            let value = base.powf(exponent);
            if value.is_nan() {
                return Err(Error::NotFinite);
            }
            return Ok(value);
        }
        Ok(base)
    }

    fn primary(&mut self) -> Result<f64, Error> {
        match self.tokens.get(self.at).copied() {
            Some(Token::Number(value)) => {
                self.at += 1;
                Ok(value)
            }
            Some(Token::Open) => {
                self.at += 1;
                self.descend()?;
                let value = self.expr()?;
                self.depth -= 1;
                match self.tokens.get(self.at) {
                    Some(Token::Close) => {
                        self.at += 1;
                        Ok(value)
                    }
                    _ => Err(Error::Syntax),
                }
            }
            _ => Err(Error::Syntax),
        }
    }
}

/// Plain text for a value: whole numbers without a point, others with up to ten decimals and no trailing zeros.
pub fn format(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    // too large or too small to be written out: a power of ten, or the label would be hundreds of characters, or "0"
    if value.abs() >= 1e21 || value.abs() < 1e-9 {
        return format!("{value:e}");
    }
    if value.fract() == 0.0 {
        return format!("{value:.0}");
    }
    let text = format!("{value:.10}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(input: &str) -> f64 {
        evaluate(input).unwrap().0
    }

    #[test]
    fn precedence_and_brackets() {
        assert_eq!(value("2+3*(4-1)"), 11.0);
        assert_eq!(value("(2+3)*4"), 20.0);
        assert_eq!(value("10-4-3"), 3.0);
        assert_eq!(value("100/10/5"), 2.0);
    }

    #[test]
    fn powers_bind_tighter_and_go_right_to_left() {
        assert_eq!(value("2^10"), 1024.0);
        assert_eq!(value("2^3^2"), 512.0);
        assert_eq!(value("2*3^2"), 18.0);
        assert_eq!(value("2^-1"), 0.5);
    }

    #[test]
    fn a_sign_in_front_of_a_power_is_outside_it() {
        assert_eq!(value("-2^2"), -4.0);
        assert_eq!(value("--3+1"), 4.0);
        assert_eq!(value("-(2+1)*2"), -6.0);
    }

    #[test]
    fn decimals_and_remainders() {
        assert_eq!(value("0.5+.25"), 0.75);
        assert_eq!(value("7 % 4"), 3.0);
        assert_eq!(value("-7 % 4"), -3.0);
        assert_eq!(format(value("1/3")), "0.3333333333");
        assert_eq!(format(value("0.1+0.2")), "0.3");
    }

    #[test]
    fn answers_only_for_sums() {
        assert_eq!(answer("2+3"), Some("5".to_owned()));
        assert_eq!(answer("1/4"), Some("0.25".to_owned()));
        assert_eq!(answer("12"), None, "a lone number is not a sum");
        assert_eq!(answer("-5"), None, "a lone sign is not a sum");
        assert_eq!(answer("(4)"), None);
        assert_eq!(answer("firefox"), None);
        assert_eq!(answer(""), None);
    }

    #[test]
    fn errors_are_not_answered() {
        assert_eq!(evaluate("1/0"), Err(Error::DivideByZero));
        assert_eq!(evaluate("5%0"), Err(Error::DivideByZero));
        assert_eq!(answer("1/0"), None);
        assert_eq!(evaluate("2+"), Err(Error::Syntax));
        assert_eq!(evaluate("(2+3"), Err(Error::Syntax));
        assert_eq!(evaluate("2+3)"), Err(Error::Syntax));
        assert_eq!(evaluate("1.2.3+1"), Err(Error::Syntax));
        assert_eq!(evaluate(".+1"), Err(Error::Syntax));
        assert_eq!(evaluate("2 3+1"), Err(Error::Syntax));
        assert_eq!(evaluate("2+abc"), Err(Error::BadChar));
        assert_eq!(evaluate("2e3+1"), Err(Error::BadChar));
    }

    #[test]
    fn results_that_are_not_finite_are_refused() {
        assert_eq!(evaluate("10^400+1"), Err(Error::NotFinite));
        assert_eq!(evaluate("(-8)^0.5+1"), Err(Error::NotFinite));
    }

    #[test]
    fn length_is_limited() {
        let long = format!("1{}", "+1".repeat(40));
        assert!(long.chars().count() > MAX_LEN);
        assert_eq!(evaluate(&long), Err(Error::TooLong));
        let fits = format!("1{}", "+1".repeat(31));
        assert_eq!(value(&fits), 32.0);
    }

    #[test]
    fn depth_is_limited() {
        // with MAX_LEN, brackets alone cannot get past the depth limit: signs can
        let fine = format!("{}1{}+1", "(".repeat(20), ")".repeat(20));
        assert_eq!(value(&fine), 2.0);
        let signs = format!("{}1+1", "-".repeat(40));
        assert_eq!(evaluate(&signs), Err(Error::TooDeep));
    }

    #[test]
    fn very_large_and_very_small_answers_are_powers_of_ten() {
        assert_eq!(answer("10^300").as_deref(), Some("1e300"));
        assert_eq!(answer("1/10^11").as_deref(), Some("1e-11"));
        assert_eq!(answer("0-1/10^12").as_deref(), Some("-1e-12"));
        assert_eq!(answer("10^20").as_deref(), Some("100000000000000000000"));
    }

    #[test]
    fn whole_numbers_print_without_a_point() {
        assert_eq!(format(-4.0), "-4");
        assert_eq!(format(0.0), "0");
        assert_eq!(format(-0.0), "0");
        assert_eq!(format(1e15), "1000000000000000");
    }
}
