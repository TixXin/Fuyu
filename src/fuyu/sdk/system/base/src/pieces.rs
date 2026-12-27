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

/// 分段接收 UTF-8 文本。一个字可以跨段。默认保留全部文字。
/// 读大文件时用 [`Self::with_limit`] 限制内存，每段用 [`Self::take`] 取走完整的字。
#[derive(Debug, Default)]
pub struct Text {
    text: String,
    cut: [u8; 4],
    pending: usize,
    taken: u64,
    limit: Option<usize>,
}

impl Text {
    /// 最多保留这么多字节，包括还没收齐的字。每段处理完可以用 [`Self::take`] 腾出空间。
    pub fn with_limit(bytes: usize) -> Self {
        Self { limit: Some(bytes), ..Self::default() }
    }

    /// 已读的字节数，也是下一段的起点。
    pub fn read(&self) -> u64 {
        self.taken + (self.text.len() + self.pending) as u64
    }

    /// 加入下一段。空段或读到 `size` 字节时返回 `Some(true)`。
    /// 不是 UTF-8、超过保留上限或分配失败时返回 `None`。
    pub fn add(&mut self, piece: &[u8], size: u64) -> Option<bool> {
        let last = piece.is_empty() || self.read().checked_add(piece.len() as u64)? >= size;
        let extra = self.pending.checked_add(piece.len())?;
        let needed = self.text.len().checked_add(extra)?;
        let limit = self.limit.unwrap_or(usize::MAX);
        if needed > limit {
            return None;
        }
        if needed > self.text.capacity() {
            let growth = self.text.capacity().saturating_mul(2).min(limit);
            self.text
                .try_reserve_exact(needed.max(growth) - self.text.len())
                .ok()?;
        }
        let mut rest = piece;
        while self.pending > 0
            && let Some((first, after)) = rest.split_first()
        {
            *self.cut.get_mut(self.pending)? = *first;
            self.pending += 1;
            rest = after;
            match std::str::from_utf8(&self.cut[..self.pending]) {
                Ok(letter) => {
                    self.text.push_str(letter);
                    self.pending = 0;
                }
                Err(broken) if broken.error_len().is_none() => {}
                Err(_) => return None,
            }
        }
        let (whole, cut) = rest.split_at(rest.len() - unfinished(rest));
        self.text.push_str(std::str::from_utf8(whole).ok()?);
        if !cut.is_empty() {
            self.cut[..cut.len()].copy_from_slice(cut);
            self.pending = cut.len();
        }
        (!last || self.pending == 0).then_some(last)
    }

    /// 取出已收齐的字。跨段的半个字留给下一段，[`Self::read`] 仍返回累计字节数。
    pub fn take(&mut self) -> String {
        self.taken += self.text.len() as u64;
        std::mem::take(&mut self.text)
    }

    /// 返回还没取走的文字。
    pub fn done(self) -> String {
        self.text
    }
}

/// 分段读取 UTF-8 文件。read 接收偏移和本段字节上限，返回本段内容和整个文件的字节数。
/// 接收方只会拿到完整字符。文件变长、变短或提前结束都报错。
pub async fn each_utf8<F: Future<Output = Result<(crate::Content, u64), crate::Failure>>>(
    limit: u64,
    mut read: impl FnMut(u64, u64) -> F,
    mut take: impl FnMut(&str) -> Result<(), crate::Failure>,
) -> Result<u64, crate::Failure> {
    use crate::{Content, Failure};
    let bad = || Failure::new(Failure::BAD_RESULT, "invalid UTF-8 or inconsistent file size");
    let mut text = Text::with_limit(STRIDE + 4);
    let mut expected = None;
    loop {
        let offset = text.read();
        let length = (STRIDE as u64).min(limit.saturating_sub(offset).max(1));
        let (content, size) = read(offset, length).await?;
        if size > limit {
            return Err(Failure::new(Failure::TOO_LARGE, "file exceeds read limit"));
        }
        let bytes = match content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            _ => return Err(bad()),
        };
        let count = bytes.len() as u64;
        if expected.replace(size).is_some_and(|old| old != size)
            || count > length || count > size.saturating_sub(offset) || (count == 0 && offset != size)
        {
            return Err(bad());
        }
        let done = text.add(&bytes, size).ok_or_else(bad)?;
        let part = text.take();
        if !part.is_empty() {
            take(&part)?;
        }
        if done {
            return Ok(size);
        }
    }
}

/// 收齐各段后返回完整文字，最多 limit 字节。
pub async fn read_utf8<F: Future<Output = Result<(crate::Content, u64), crate::Failure>>>(
    limit: u64,
    read: impl FnMut(u64, u64) -> F,
) -> Result<String, crate::Failure> {
    let mut result = String::new();
    each_utf8(limit, read, |part| {
        result.try_reserve(part.len()).map_err(|_| crate::Failure::new(crate::Failure::TOO_LARGE, "cannot allocate text"))?;
        result.push_str(part);
        Ok(())
    }).await?;
    Ok(result)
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
    fn only_received_bytes_need_room_even_when_the_file_is_huge() {
        let mut text = Text::default();
        assert_eq!(text.add(b"a", u64::MAX), Some(false));
        assert_eq!(text.done(), "a");
        let mut text = Text::with_limit(4);
        assert_eq!(text.add(b"a\xf0\x9f", u64::MAX), Some(false));
        assert_eq!(text.add(b"\x99\x82", 5), None);
        assert_eq!(text.take(), "a");
        assert_eq!(text.read(), 3);
        assert_eq!(text.add(b"\x99\x82", 5), Some(true));
        assert_eq!(text.take(), "🙂");
        assert_eq!(text.read(), 5);
        assert!(text.done().is_empty());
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
