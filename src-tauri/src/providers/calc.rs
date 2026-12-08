//! Inline calculator. A small recursive-descent parser over `f64`.
//!
//! Grammar:
//! ```text
//! expr   = term (('+' | '-') term)*
//! term   = unary (('*' | '/' | '%') unary | implicit-mul)*
//! unary  = ('-' | '+') unary | power
//! power  = postfix ('^' unary)?          (right-associative)
//! postfix= atom '!'*
//! atom   = number | ident | ident '(' expr (',' expr)* ')' | '(' expr ')'
//! ```

use super::{Action, Candidate, Kind, Provider, QueryCtx};

pub struct CalcProvider;

impl Provider for CalcProvider {
    fn name(&self) -> &'static str {
        "calc"
    }

    fn query(&self, query: &str, _ctx: &QueryCtx) -> Vec<Candidate> {
        let expr = query.trim().trim_start_matches('=').trim();
        if !looks_like_maths(expr) {
            return Vec::new();
        }
        match evaluate(expr) {
            Ok(value) if value.is_finite() => {
                let text = format_number(value);
                vec![Candidate {
                    id: "calc".into(),
                    title: text.clone(),
                    subtitle: format!("{expr} = {text}  ·  Enter to copy"),
                    kind: Kind::Calc,
                    action: Action::Copy { text },
                    actions: Vec::new(),
                    icon_path: None,
                    confirm: None,
                    // Above any fuzzy app match: if it parses as maths, the
                    // user almost certainly wants the answer.
                    score: 10_000,
                }]
            }
            _ => Vec::new(),
        }
    }
}

/// Cheap pre-check so plain words ("e", "pi", "notepad") are not treated as
/// maths: we need a digit, plus either an operator or a function call.
fn looks_like_maths(s: &str) -> bool {
    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let has_operator = s.chars().any(|c| "+-*/%^()!".contains(c));
    let is_bare_number = s.parse::<f64>().is_ok();
    has_operator && !is_bare_number
}

pub fn format_number(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    // 12 significant digits, trailing zeros trimmed.
    let s = format!(
        "{:.*}",
        12usize.saturating_sub(v.abs().log10().max(0.0) as usize),
        v
    );
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

const MAX_INPUT: usize = 500;

#[derive(Debug, PartialEq)]
pub struct CalcError(pub String);

pub fn evaluate(input: &str) -> Result<f64, CalcError> {
    // The parser recurses, so a huge paste could overflow the stack.
    if input.len() > MAX_INPUT {
        return Err(CalcError("too long".into()));
    }
    let mut p = Parser {
        chars: input.chars().filter(|c| !c.is_whitespace()).collect(),
        pos: 0,
    };
    let v = p.expr()?;
    if p.pos != p.chars.len() {
        return Err(CalcError(format!("unexpected '{}'", p.chars[p.pos])));
    }
    Ok(v)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<f64, CalcError> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('-') {
                v -= self.term()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn term(&mut self) -> Result<f64, CalcError> {
        let mut v = self.unary()?;
        loop {
            match self.peek() {
                // `x` is accepted as a multiplication sign (no identifiers
                // start with it).
                Some('*') | Some('x') | Some('×') => {
                    self.pos += 1;
                    v *= self.unary()?;
                }
                Some('/') | Some('÷') => {
                    self.pos += 1;
                    let d = self.unary()?;
                    if d == 0.0 {
                        return Err(CalcError("division by zero".into()));
                    }
                    v /= d;
                }
                Some('%') => {
                    self.pos += 1;
                    v %= self.unary()?;
                }
                // Implicit multiplication: 2pi, 2(3+4), (1+2)(3+4)
                Some(c) if c == '(' || c.is_alphabetic() => {
                    v *= self.power()?;
                }
                _ => return Ok(v),
            }
        }
    }

    fn unary(&mut self) -> Result<f64, CalcError> {
        if self.eat('-') {
            return Ok(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<f64, CalcError> {
        let base = self.postfix()?;
        if self.eat('^') {
            let exp = self.unary()?;
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<f64, CalcError> {
        let mut v = self.atom()?;
        while self.eat('!') {
            v = factorial(v)?;
        }
        Ok(v)
    }

    fn atom(&mut self) -> Result<f64, CalcError> {
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let v = self.expr()?;
                if !self.eat(')') {
                    return Err(CalcError("missing ')'".into()));
                }
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_alphabetic() => self.ident(),
            Some(c) => Err(CalcError(format!("unexpected '{c}'"))),
            None => Err(CalcError("unexpected end".into())),
        }
    }

    fn number(&mut self) -> Result<f64, CalcError> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '.' || c == '_') {
            self.pos += 1;
        }
        // Scientific notation: 1e3, 2.5E-4
        if matches!(self.peek(), Some('e') | Some('E')) {
            let save = self.pos;
            self.pos += 1;
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.pos += 1;
            }
            if matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                    self.pos += 1;
                }
            } else {
                self.pos = save;
            }
        }
        let s: String = self.chars[start..self.pos]
            .iter()
            .filter(|c| **c != '_')
            .collect();
        s.parse::<f64>()
            .map_err(|_| CalcError(format!("bad number '{s}'")))
    }

    fn ident(&mut self) -> Result<f64, CalcError> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_alphanumeric()) {
            self.pos += 1;
        }
        let name: String = self.chars[start..self.pos]
            .iter()
            .collect::<String>()
            .to_lowercase();
        match name.as_str() {
            "pi" | "π" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            "tau" => return Ok(std::f64::consts::TAU),
            _ => {}
        }
        if !self.eat('(') {
            return Err(CalcError(format!("unknown name '{name}'")));
        }
        let mut args = vec![self.expr()?];
        while self.eat(',') {
            args.push(self.expr()?);
        }
        if !self.eat(')') {
            return Err(CalcError("missing ')'".into()));
        }
        call(&name, &args)
    }
}

fn call(name: &str, args: &[f64]) -> Result<f64, CalcError> {
    let one = |f: fn(f64) -> f64| -> Result<f64, CalcError> {
        match args {
            [x] => Ok(f(*x)),
            _ => Err(CalcError(format!("{name}() takes 1 argument"))),
        }
    };
    match name {
        "sqrt" => one(f64::sqrt),
        "cbrt" => one(f64::cbrt),
        "abs" => one(f64::abs),
        "sin" => one(f64::sin),
        "cos" => one(f64::cos),
        "tan" => one(f64::tan),
        "asin" => one(f64::asin),
        "acos" => one(f64::acos),
        "atan" => one(f64::atan),
        "ln" => one(f64::ln),
        "log" => match args {
            [x] => Ok(x.log10()),
            [x, base] => Ok(x.log(*base)),
            _ => Err(CalcError("log() takes 1 or 2 arguments".into())),
        },
        "exp" => one(f64::exp),
        "floor" => one(f64::floor),
        "ceil" => one(f64::ceil),
        "round" => one(f64::round),
        "min" | "max" if !args.is_empty() => Ok(args.iter().copied().fold(
            if name == "min" {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            },
            if name == "min" { f64::min } else { f64::max },
        )),
        _ => Err(CalcError(format!("unknown function '{name}'"))),
    }
}

fn factorial(v: f64) -> Result<f64, CalcError> {
    if v < 0.0 || v != v.trunc() || v > 170.0 {
        return Err(CalcError("factorial needs an integer 0..=170".into()));
    }
    Ok((1..=v as u64).fold(1.0, |acc, n| acc * n as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(s: &str) -> f64 {
        evaluate(s).unwrap_or_else(|e| panic!("{s}: {e:?}"))
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(eval("1+2*3"), 7.0);
        assert_eq!(eval("(1+2)*3"), 9.0);
        assert_eq!(eval("10/4"), 2.5);
        assert_eq!(eval("10 % 4"), 2.0);
        assert_eq!(eval("2^3^2"), 512.0);
        assert_eq!(eval("-2^2"), -4.0);
        assert_eq!(eval("2*-3"), -6.0);
        assert_eq!(eval("1_000 * 3"), 3000.0);
        assert_eq!(eval("1.5e3 + 1"), 1501.0);
    }

    #[test]
    fn functions_constants_and_implicit_mul() {
        assert_eq!(eval("sqrt(16)"), 4.0);
        assert_eq!(eval("max(1, 7, 3)"), 7.0);
        assert_eq!(eval("log(100)"), 2.0);
        assert_eq!(eval("5!"), 120.0);
        assert!((eval("2pi") - std::f64::consts::TAU).abs() < 1e-12);
        assert_eq!(eval("2(3+4)"), 14.0);
    }

    #[test]
    fn errors() {
        assert!(evaluate("1/0").is_err());
        assert!(evaluate("(1+2").is_err());
        assert!(evaluate("foo(2)").is_err());
        assert!(evaluate("2 +").is_err());
    }

    #[test]
    fn formatting() {
        assert_eq!(format_number(4.0), "4");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(1.0 / 3.0), "0.333333333333");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(-0.0), "0");
    }

    #[test]
    fn only_triggers_on_maths() {
        assert!(looks_like_maths("2+2"));
        assert!(looks_like_maths("sqrt(2)"));
        assert!(!looks_like_maths("notepad"));
        assert!(!looks_like_maths("42"));
        assert!(!looks_like_maths("pi"));
    }

    #[test]
    fn provider_returns_copy_action() {
        let fuzzy = crate::fuzzy::Fuzzy::new();
        let ctx = QueryCtx {
            fuzzy: &fuzzy,
            frequent: &[],
        };
        let r = CalcProvider.query("= 6*7", &ctx);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].action, Action::Copy { text: "42".into() });
        assert!(CalcProvider.query("chrome", &ctx).is_empty());
    }
}
