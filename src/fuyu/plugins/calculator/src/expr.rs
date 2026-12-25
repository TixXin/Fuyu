use std::collections::BTreeMap;
use std::f64::consts::{E, PI};

const MAX_INPUT_CHARS: usize = 1_000;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Op(char),
    Name(String),
    LParen,
    RParen,
    Comma,
}

fn clean_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

fn settle(value: f64, scale: f64) -> f64 {
    if value.abs() <= scale * 4.0 * f64::EPSILON {
        0.0
    } else {
        clean_zero(value)
    }
}

fn sine(deg: f64) -> f64 {
    settle((deg * PI / 180.0).sin(), 1.0)
}

fn cosine(deg: f64) -> f64 {
    settle((deg * PI / 180.0).cos(), 1.0)
}

fn normalize(input: &str) -> String {
    let mut stage = String::with_capacity(input.len() + 8);
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '×' | '＊' | '✕' | '·' => stage.push('*'),
            '÷' | '／' => stage.push('/'),
            '＋' => stage.push('+'),
            '－' | '−' | '—' => stage.push('-'),
            '（' => stage.push('('),
            '）' => stage.push(')'),
            '，' => stage.push(','),
            '。' => stage.push('.'),
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                stage.push('^');
            }
            '√' => stage.push_str(" sqrt "),
            other => stage.push(other),
        }
    }
    replace_x_multiply(&stage)
}

fn ends_value_left(before: &str) -> bool {
    let trimmed = before.trim_end();
    let Some(last) = trimmed.chars().next_back() else {
        return false;
    };
    if last.is_ascii_digit() || matches!(last, ')' | '%' | '!' | 'π') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    for word in ["ans", "pi"] {
        if let Some(prefix) = lower.strip_suffix(word) {
            let boundary = prefix
                .chars()
                .next_back()
                .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != 'π');
            if boundary {
                return true;
            }
        }
    }
    false
}

fn starts_factor_right(after: &str) -> bool {
    let trimmed = after.trim_start();
    trimmed.chars().next().is_some_and(|ch| {
        ch.is_ascii_digit() || ch.is_ascii_alphabetic() || matches!(ch, '.' | '(' | 'π')
    })
}

fn replace_x_multiply(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (idx, ch) in text.char_indices() {
        if matches!(ch, 'x' | 'X') {
            let before = &text[..idx];
            let after = &text[idx + ch.len_utf8()..];
            let attached_left_alpha = before
                .chars()
                .next_back()
                .is_some_and(|prev| prev.is_ascii_alphabetic());
            let attached_right_alnum = after
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_alphabetic());
            let inside_ident = attached_left_alpha && attached_right_alnum && !ends_value_left(before);
            if !inside_ident && ends_value_left(before) && starts_factor_right(after) {
                out.push('*');
                continue;
            }
        }
        out.push(ch);
    }
    out
}

fn scan_exponent(bytes: &[u8]) -> usize {
    if bytes.is_empty() || !matches!(bytes[0], b'e' | b'E') {
        return 0;
    }
    let mut pos = 1;
    if pos < bytes.len() && matches!(bytes[pos], b'+' | b'-') {
        pos += 1;
    }
    let start_digits = pos;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos > start_digits { pos } else { 0 }
}

fn scan_grouped_number(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    let mut head = 0;
    while head < bytes.len() && head < 3 && bytes[head].is_ascii_digit() {
        head += 1;
    }
    if head == 0 {
        return None;
    }
    let mut pos = head;
    let mut groups = 0;
    while pos + 4 <= bytes.len() && bytes[pos] == b',' {
        if bytes[pos + 1..pos + 4].iter().all(u8::is_ascii_digit) {
            pos += 4;
            groups += 1;
        } else {
            break;
        }
    }
    if groups == 0 || (pos < bytes.len() && bytes[pos].is_ascii_digit()) {
        return None;
    }
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
    }
    pos += scan_exponent(&bytes[pos..]);
    Some(pos)
}

fn scan_plain_number(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = 0;
    if bytes[0].is_ascii_digit() {
        pos += 1;
        while pos < bytes.len() && (bytes[pos].is_ascii_digit() || bytes[pos] == b'_') {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'.' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                pos += 1;
            }
        }
    } else if bytes.len() >= 2 && bytes[0] == b'.' && bytes[1].is_ascii_digit() {
        pos += 2;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
    } else {
        return None;
    }
    pos += scan_exponent(&bytes[pos..]);
    Some(pos)
}

fn scan_name(rest: &str) -> Option<usize> {
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_ascii_alphabetic() && first != 'π' {
        return None;
    }
    let mut end = first.len_utf8();
    for (idx, ch) in chars {
        if ch.is_ascii_alphanumeric() {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    Some(end)
}

fn tokenize(input: &str) -> Result<Vec<Token>, &'static str> {
    if input.chars().count() > MAX_INPUT_CHARS {
        return Err("too long");
    }
    let text = normalize(input);
    let mut tokens = Vec::new();
    let mut calls = Vec::new();
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        let ch = rest.chars().next().ok_or("end")?;
        if ch.is_whitespace() {
            index += ch.len_utf8();
            continue;
        }
        let in_call = calls.last().copied().unwrap_or(false);
        let num_len = if in_call { None } else { scan_grouped_number(rest) }
            .or_else(|| scan_plain_number(rest));
        if let Some(len) = num_len {
            if matches!(tokens.last(), Some(Token::Num(_))) {
                return Err("two numbers in a row");
            }
            let cleaned: String = rest[..len]
                .chars()
                .filter(|c| *c != ',' && *c != '_')
                .collect();
            let value = cleaned.parse::<f64>().map_err(|_| "bad number")?;
            tokens.push(Token::Num(value));
            index += len;
            continue;
        }
        if let Some(len) = scan_name(rest) {
            tokens.push(Token::Name(rest[..len].to_lowercase()));
            index += len;
            continue;
        }
        match ch {
            '+' | '-' | '*' | '/' | '^' | '%' | '!' => tokens.push(Token::Op(ch)),
            '(' => {
                calls.push(matches!(tokens.last(), Some(Token::Name(_))));
                tokens.push(Token::LParen);
            }
            ')' => {
                calls.pop();
                tokens.push(Token::RParen);
            }
            ',' => tokens.push(Token::Comma),
            _ => return Err("unexpected character"),
        }
        index += ch.len_utf8();
    }
    Ok(tokens)
}

fn factorial(value: f64) -> Result<f64, &'static str> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 {
        return Err("factorial needs a whole number");
    }
    if value > 170.0 {
        return Ok(f64::INFINITY);
    }
    let upper = value as u32;
    let mut acc = 1.0_f64;
    for n in 2..=upper {
        acc *= f64::from(n);
    }
    Ok(acc)
}

fn apply_fn(name: &str, args: &[f64]) -> Result<f64, &'static str> {
    let one = || -> Result<f64, &'static str> {
        if args.len() == 1 { Ok(args[0]) } else { Err("arity") }
    };
    let out = match name {
        "sqrt" => one()?.sqrt(),
        "cbrt" => one()?.cbrt(),
        "abs" => one()?.abs(),
        "ln" => one()?.ln(),
        "lg" => one()?.log10(),
        "log2" => one()?.log2(),
        "exp" => one()?.exp(),
        "sin" => sine(one()?),
        "cos" => cosine(one()?),
        "tan" => {
            let deg = one()?;
            clean_zero(sine(deg) / cosine(deg))
        }
        "asin" => one()?.asin() * 180.0 / PI,
        "acos" => one()?.acos() * 180.0 / PI,
        "atan" => one()?.atan() * 180.0 / PI,
        "floor" => one()?.floor(),
        "ceil" => one()?.ceil(),
        "log" => match args {
            [value] => value.log10(),
            [value, base] => value.ln() / base.ln(),
            _ => return Err("arity"),
        },
        "round" => match args {
            [value] => clean_zero(value.round()),
            [value, digits] => {
                if !digits.is_finite() || digits.abs() > 20.0 {
                    return Err("bad digits");
                }
                let factor = 10_f64.powf(digits.trunc());
                clean_zero((value * factor).round() / factor)
            }
            _ => return Err("arity"),
        },
        "min" => {
            if args.is_empty() || args.iter().any(|v| v.is_nan()) {
                return Err("arity");
            }
            args.iter().copied().fold(f64::INFINITY, f64::min)
        }
        "max" => {
            if args.is_empty() || args.iter().any(|v| v.is_nan()) {
                return Err("arity");
            }
            args.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        }
        _ => return Err("unknown function"),
    };
    Ok(clean_zero(out))
}

fn is_known_fn(name: &str) -> bool {
    matches!(
        name,
        "sqrt"
            | "cbrt"
            | "abs"
            | "ln"
            | "log"
            | "lg"
            | "log2"
            | "exp"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "round"
            | "floor"
            | "ceil"
            | "min"
            | "max"
    )
}

struct Parser<'a> {
    tokens: &'a [Token],
    vars: &'a BTreeMap<String, f64>,
    index: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn parse(&mut self) -> Result<f64, &'static str> {
        if self.tokens.is_empty() {
            return Err("empty");
        }
        let value = self.expression()?;
        if self.index < self.tokens.len() {
            return Err("unexpected token");
        }
        Ok(clean_zero(value))
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn is_op(&self, target: char) -> bool {
        matches!(self.peek(), Some(Token::Op(op)) if *op == target)
    }

    fn enter(&mut self) -> Result<(), &'static str> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { Err("too deep") } else { Ok(()) }
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn expression(&mut self) -> Result<f64, &'static str> {
        self.enter()?;
        let mut value = self.term();
        if value.is_ok() {
            while self.is_op('+') || self.is_op('-') {
                let op = match self.tokens[self.index] {
                    Token::Op(ch) => ch,
                    _ => unreachable!(),
                };
                self.index += 1;
                let start = self.index;
                let right = match self.term() {
                    Ok(v) => v,
                    Err(err) => {
                        self.leave();
                        return Err(err);
                    }
                };
                let left = value.unwrap_or(0.0);
                let share = if self.is_bare_percent(start) { left * right } else { right };
                let combined = if op == '+' { left + share } else { left - share };
                value = Ok(settle(combined, left.abs().max(share.abs())));
            }
        }
        self.leave();
        value
    }

    fn is_bare_percent(&self, start: usize) -> bool {
        let slice = &self.tokens[start..self.index];
        let Some((last, head)) = slice.split_last() else {
            return false;
        };
        if *last != Token::Op('%') {
            return false;
        }
        head.iter().all(|token| {
            matches!(token, Token::Num(_) | Token::LParen | Token::RParen)
                || matches!(token, Token::Op(op) if *op != '%')
        })
    }

    fn starts_factor(&self) -> bool {
        matches!(self.peek(), Some(Token::Num(_) | Token::Name(_) | Token::LParen))
    }

    fn term(&mut self) -> Result<f64, &'static str> {
        let mut value = self.unary()?;
        loop {
            if self.is_op('*') || self.is_op('/') {
                let op = match self.tokens[self.index] {
                    Token::Op(ch) => ch,
                    _ => unreachable!(),
                };
                self.index += 1;
                let right = self.unary()?;
                value = if op == '*' { value * right } else { value / right };
            } else if self.starts_factor() {
                value *= self.unary()?;
            } else {
                return Ok(value);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, &'static str> {
        self.enter()?;
        let out = if self.is_op('-') {
            self.index += 1;
            self.unary().map(|v| -v)
        } else if self.is_op('+') {
            self.index += 1;
            self.unary()
        } else {
            self.power()
        };
        self.leave();
        out
    }

    fn power(&mut self) -> Result<f64, &'static str> {
        let base = self.postfix()?;
        if self.is_op('^') {
            self.index += 1;
            let exp = self.unary()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn postfix(&mut self) -> Result<f64, &'static str> {
        let mut value = self.primary()?;
        loop {
            if self.is_op('%') {
                self.index += 1;
                value /= 100.0;
            } else if self.is_op('!') {
                self.index += 1;
                value = factorial(value)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn expect_rparen(&mut self) -> Result<(), &'static str> {
        if matches!(self.peek(), Some(Token::RParen)) {
            self.index += 1;
            Ok(())
        } else {
            Err("missing )")
        }
    }

    fn primary(&mut self) -> Result<f64, &'static str> {
        let token = self.peek().cloned().ok_or("incomplete")?;
        self.index += 1;
        match token {
            Token::Num(value) => Ok(value),
            Token::LParen => {
                let value = self.expression()?;
                if self.peek().is_some() {
                    self.expect_rparen()?;
                }
                Ok(value)
            }
            Token::Name(name) => {
                if let Some(&var) = self.vars.get(&name) {
                    return Ok(var);
                }
                match name.as_str() {
                    "pi" | "π" => return Ok(PI),
                    "e" => return Ok(E),
                    _ => {}
                }
                if !is_known_fn(&name) {
                    return Err("unknown identifier");
                }
                if !matches!(self.peek(), Some(Token::LParen)) {
                    let arg = self.power()?;
                    return apply_fn(&name, &[arg]);
                }
                self.index += 1;
                let mut args = vec![self.expression()?];
                while matches!(self.peek(), Some(Token::Comma)) {
                    self.index += 1;
                    args.push(self.expression()?);
                }
                if self.peek().is_some() {
                    self.expect_rparen()?;
                }
                apply_fn(&name, &args)
            }
            _ => Err("unexpected token"),
        }
    }
}

pub fn evaluate(input: &str, vars: &BTreeMap<String, f64>) -> Result<f64, &'static str> {
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens: &tokens, vars, index: 0, depth: 0 };
    parser.parse()
}

pub fn try_evaluate(input: &str, vars: &BTreeMap<String, f64>) -> Option<f64> {
    let value = evaluate(input, vars).ok()?;
    (!value.is_nan()).then_some(value)
}

pub fn try_eval(input: &str) -> Option<f64> {
    try_evaluate(input, &BTreeMap::new())
}
