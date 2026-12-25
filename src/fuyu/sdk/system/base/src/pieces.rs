//! Reading a long text file piece by piece, and cutting a long JSON text into its parts, resting on
//! the way.
//!
//! Reading a whole file with `serde_json` takes about 100 units of work a byte, all in one turn, so
//! a file of ten megabytes is more than a plugin may do for one message. [`Text`] checks each piece in
//! the turn that brought it. [`fields`] and [`items`] only look for where each part begins and ends; read the parts you want with `serde_json` afterwards. What is
//! inside a part is not checked.

use crate::timer::Pace;

const STRIDE: usize = 256 << 10;
const LIGHTER: usize = 8;

/// A UTF-8 text that arrives in pieces cut anywhere, even inside a letter.
#[derive(Debug, Default)]
pub struct Text {
    text: String,
    cut: Vec<u8>,
}

impl Text {
    /// How many bytes have come so far: where the next piece begins.
    pub fn read(&self) -> u64 {
        (self.text.len() + self.cut.len()) as u64
    }

    /// Adds the next piece of a file of `size` bytes, and says whether that was the last one; an
    /// empty piece is always the last. `None` when it is not UTF-8.
    pub fn add(&mut self, piece: &[u8], size: u64) -> Option<bool> {
        let last = piece.is_empty() || self.read() + piece.len() as u64 >= size;
        if self.read() == 0 && !last {
            self.text.reserve_exact(usize::try_from(size).ok()?);
        }
        let mut rest = piece;
        while !self.cut.is_empty()
            && let Some((first, after)) = rest.split_first()
        {
            self.cut.push(*first);
            rest = after;
            match std::str::from_utf8(&self.cut) {
                Ok(letter) => {
                    self.text.push_str(letter);
                    self.cut.clear();
                }
                Err(broken) if broken.error_len().is_none() => {}
                Err(_) => return None,
            }
        }
        let (whole, cut) = rest.split_at(rest.len() - unfinished(rest));
        self.text.push_str(std::str::from_utf8(whole).ok()?);
        self.cut.extend_from_slice(cut);
        (!last || self.cut.is_empty()).then_some(last)
    }

    /// The text so far.
    pub fn done(self) -> String {
        self.text
    }
}

fn unfinished(bytes: &[u8]) -> usize {
    let tail = bytes
        .iter()
        .rev()
        .take(3)
        .position(|byte| byte & 0xC0 != 0x80);
    tail.map_or(0, |after| {
        let width = match bytes[bytes.len() - 1 - after] {
            0xF0.. => 4,
            0xE0.. => 3,
            0xC0.. => 2,
            _ => 1,
        };
        if width > after + 1 { after + 1 } else { 0 }
    })
}

struct Scan {
    at: usize,
    depth: usize,
    quoted: bool,
}

impl Scan {
    /// Where the value that starts here ends, or `None` when it goes on past `until`.
    fn run(&mut self, bytes: &[u8], until: usize) -> Option<usize> {
        while self.at < until {
            let byte = bytes[self.at];
            self.at += 1;
            if self.quoted {
                match byte {
                    b'\\' => self.at += 1,
                    b'"' => {
                        self.quoted = false;
                        if self.depth == 0 {
                            return Some(self.at);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            match byte {
                b'"' => self.quoted = true,
                b'{' | b'[' => self.depth += 1,
                b'}' | b']' if self.depth > 1 => self.depth -= 1,
                b'}' | b']' if self.depth == 1 => return Some(self.at),
                b'}' | b']' | b',' | b':' | b' ' | b'\n' | b'\r' | b'\t' if self.depth == 0 => {
                    return Some(self.at - 1);
                }
                _ => {}
            }
        }
        None
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<u8> {
        let rest = &self.text.as_bytes()[self.at.min(self.text.len())..];
        let blank = rest
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count();
        self.at += blank;
        rest.get(blank).copied()
    }

    fn eat(&mut self, wanted: u8) -> Option<()> {
        (self.next()? == wanted).then(|| self.at += 1)
    }

    async fn value(&mut self, pace: &mut Pace) -> Option<&'a str> {
        self.next()?;
        let (from, bytes) = (self.at, self.text.as_bytes());
        let mut scan = Scan {
            at: from,
            depth: 0,
            quoted: false,
        };
        loop {
            let begun = scan.at;
            let ended = scan.run(bytes, bytes.len().min(begun + STRIDE));
            pace.spend((scan.at - begun) / LIGHTER).await;
            if let Some(end) = ended {
                self.at = end;
                return self.text.get(from..end).filter(|value| !value.is_empty());
            }
            if scan.at >= bytes.len() {
                return None;
            }
        }
    }

    /// Whether another part follows; `None` when the text is not made as it should be.
    fn more(&mut self, close: u8) -> Option<bool> {
        match self.next()? {
            b',' => {
                self.at += 1;
                (self.next()? != close).then_some(true)
            }
            byte if byte == close => {
                self.at += 1;
                self.next().is_none().then_some(false)
            }
            _ => None,
        }
    }
}

/// The names and values of a JSON object, in the order they are written. `None` when the text is
/// not one object.
pub async fn fields<'a>(text: &'a str, pace: &mut Pace) -> Option<Vec<(String, &'a str)>> {
    let mut reader = Reader { text, at: 0 };
    let mut found = Vec::new();
    reader.eat(b'{')?;
    if reader.next()? == b'}' {
        return (!reader.more(b'}')?).then_some(found);
    }
    loop {
        let name = serde_json::from_str(reader.value(pace).await?).ok()?;
        reader.eat(b':')?;
        found.push((name, reader.value(pace).await?));
        if !reader.more(b'}')? {
            return Some(found);
        }
    }
}

/// The values of a JSON array. `None` when the text is not one array.
pub async fn items<'a>(text: &'a str, pace: &mut Pace) -> Option<Vec<&'a str>> {
    let mut reader = Reader { text, at: 0 };
    let mut found = Vec::new();
    reader.eat(b'[')?;
    if reader.next()? == b']' {
        return (!reader.more(b']')?).then_some(found);
    }
    loop {
        found.push(reader.value(pace).await?);
        if !reader.more(b']')? {
            return Some(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::Arc;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::timer::FakeTimer;

    fn at_once<T>(work: impl Future<Output = T>) -> T {
        let mut work = Box::pin(work);
        match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the made-up timer answers at once"),
        }
    }

    fn object(text: &str) -> Option<Vec<(String, &str)>> {
        at_once(async { fields(text, &mut Pace::new(Arc::new(FakeTimer::default()))).await })
    }

    fn array(text: &str) -> Option<Vec<&str>> {
        at_once(async { items(text, &mut Pace::new(Arc::new(FakeTimer::default()))).await })
    }

    #[test]
    fn a_text_cut_anywhere_is_put_together_again() {
        let whole = "a待办é🙂,b";
        let size = whole.len() as u64;
        for step in 1..=whole.len() {
            let mut text = Text::default();
            let mut ends = Vec::new();
            for piece in whole.as_bytes().chunks(step) {
                ends.push(text.add(piece, size).expect("good text"));
            }
            assert_eq!(ends.iter().filter(|end| **end).count(), 1, "{step}");
            assert_eq!((ends.last(), text.read()), (Some(&true), size));
            assert_eq!(text.done(), whole);
        }
        assert_eq!(Text::default().add(b"", 0), Some(true));
    }

    #[test]
    fn a_text_with_broken_letters_is_refused() {
        for (first, second) in [
            (&b"a\xFFb"[..], &b""[..]),
            (b"a\xE5", b"b"),
            (b"a\xE5\xBE", b""),
            (b"a\x80", b""),
            (b"", b"\xE5\xBE"),
        ] {
            let mut text = Text::default();
            let size = (first.len() + second.len()) as u64;
            let fine = text
                .add(first, size + u64::from(second.is_empty()))
                .is_some()
                && text.add(second, size).is_some();
            assert!(!fine, "{first:?} {second:?}");
        }
    }

    #[test]
    fn parts_are_found_whatever_is_inside_them() {
        let text = r#" { "a" : 1 , "b\n":[1,{"x":"]}\"\\"}], "c":"待办,\\" ,"d":null,"e":{}} "#;
        let parts = object(text).expect("an object");
        let named: Vec<(&str, &str)> = parts
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect();
        let wanted = [
            ("a", "1"),
            ("b\n", r#"[1,{"x":"]}\"\\"}]"#),
            ("c", r#""待办,\\""#),
            ("d", "null"),
            ("e", "{}"),
        ];
        assert_eq!(named, wanted);
        assert_eq!(
            array("[1, \"a]\" ,[2 , 3],{\"b\":4}]"),
            Some(vec!["1", "\"a]\"", "[2 , 3]", "{\"b\":4}"])
        );
        assert_eq!(
            (object("{}"), array(" [ ] ")),
            (Some(Vec::new()), Some(Vec::new()))
        );
    }

    #[test]
    fn a_text_that_is_cut_off_or_something_else_is_refused() {
        for bad in [
            "",
            "{",
            "{\"a\"",
            "{\"a\":",
            "{\"a\":1",
            "{\"a\":1,}",
            "{\"a\":1} x",
            "{\"a\":\"\\",
            "{a:1}",
            "[1]",
            "{,}",
            "{\"a\" 1}",
        ] {
            assert_eq!(object(bad), None, "{bad}");
        }
        for bad in [
            "[", "[1", "[1,", "[1,]", "[,1]", "[1 2]", "[\"a", "[[1]", "{}", "[1]]",
        ] {
            assert_eq!(array(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_long_text_is_cut_in_several_turns() {
        let text = format!("[\"{}\",2]", "a".repeat(8 << 20));
        let timer = Arc::new(FakeTimer::default());
        let mut pace = Pace::new(timer.clone());
        let parts = at_once(items(&text, &mut pace)).expect("an array");
        assert_eq!((parts.len(), parts[1]), (2, "2"));
        assert!(timer.waits().len() >= 3, "{:?}", timer.waits());
    }
}
