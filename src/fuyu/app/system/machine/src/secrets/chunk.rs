use serde_json::Value;

const MARK: &str = "__fuyu_chunked__";
const VERSION: u64 = 1;
const MOST: u64 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Pieces {
    pub count: usize,
    pub turned: bool,
}

impl Pieces {
    pub fn of(entry: &str) -> Option<Self> {
        let read: Value = serde_json::from_str(entry).ok()?;
        if read.get(MARK)?.as_u64()? != VERSION {
            return None;
        }
        let count = read.get("chunks")?.as_u64()?;
        (1..=MOST).contains(&count).then(|| Self {
            count: count as usize,
            turned: read.get("turn").and_then(Value::as_u64) == Some(1),
        })
    }

    pub fn entry(self) -> String {
        let count = self.count;
        let turn = if self.turned { r#","turn":1"# } else { "" };
        format!(r#"{{"{MARK}":{VERSION},"chunks":{count}{turn}}}"#)
    }

    pub fn accounts(self, name: &str) -> impl Iterator<Item = String> {
        let set = if self.turned { "b-" } else { "" };
        (0..self.count).map(move |index| format!("{name}:chunk-{set}{index}"))
    }
}

pub(super) fn size(text: &str) -> usize {
    text.encode_utf16().count() * 2
}

pub(super) fn split(text: &str, room: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (at, letter) in text.char_indices() {
        let bytes = letter.len_utf16() * 2;
        if used > 0 && used + bytes > room {
            pieces.push(&text[start..at]);
            (start, used) = (at, 0);
        }
        used += bytes;
    }
    pieces.push(&text[start..]);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_fit_and_never_cut_a_letter_in_two() {
        let text = "ab😀cd字";
        let pieces = split(text, 4);
        assert_eq!(pieces, ["ab", "😀", "cd", "字"]);
        assert_eq!(pieces.concat(), text);
        assert_eq!(split("abc", usize::MAX), ["abc"]);
    }

    #[test]
    fn the_first_set_is_written_as_the_old_app_wrote_it() {
        let first = Pieces {
            count: 3,
            turned: false,
        };
        assert_eq!(first.entry(), r#"{"__fuyu_chunked__":1,"chunks":3}"#);
        assert_eq!(Pieces::of(&first.entry()), Some(first));
        assert_eq!(
            first.accounts("sub2api").last().as_deref(),
            Some("sub2api:chunk-2")
        );
        let second = Pieces {
            count: 1,
            turned: true,
        };
        assert_eq!(Pieces::of(&second.entry()), Some(second));
        assert_eq!(second.accounts("k").next().as_deref(), Some("k:chunk-b-0"));
    }

    #[test]
    fn anything_else_is_a_plain_value() {
        for entry in [
            "hunter2",
            "{}",
            r#"{"chunks":2}"#,
            r#"{"__fuyu_chunked__":2,"chunks":2}"#,
            r#"{"__fuyu_chunked__":1,"chunks":0}"#,
            r#"{"__fuyu_chunked__":1,"chunks":33}"#,
        ] {
            assert_eq!(Pieces::of(entry), None, "{entry}");
        }
    }
}
