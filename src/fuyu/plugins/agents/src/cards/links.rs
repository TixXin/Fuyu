const AROUND: &[char] = &['(', ')', '[', ']', '{', '}', '<', '>', ',', '.', ';', ':', '!', '?', '\'', '"', '*', '_', '`', '~', '、', '。', '，', '：', '（', '）', '「', '」'];

#[derive(Debug, PartialEq)]
pub struct Link {
    pub text: String,
    pub target: String,
    pub misleading: bool,
}

fn text_before(source: &str) -> Option<&str> {
    let mut depth = 0usize;
    for (at, ch) in source.char_indices().rev() {
        match ch {
            ']' => depth += 1,
            '[' if depth == 0 => return Some(&source[at + 1..]),
            '[' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn target_after(source: &str) -> &str {
    let source = source.trim_start();
    if let Some(inside) = source.strip_prefix('<') {
        return &inside[..inside.find(['>', '\n']).unwrap_or(inside.len())];
    }
    let (mut depth, mut escaped) = (0usize, false);
    for (at, ch) in source.char_indices() {
        match ch {
            _ if ch.is_whitespace() => return &source[..at],
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => return &source[..at],
            ')' => depth -= 1,
            _ => {}
        }
    }
    source
}

fn address(value: &str) -> String {
    let mut rest = value.trim();
    for scheme in ["https://", "http://", "mailto:"] {
        if rest.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)) {
            rest = &rest[scheme.len()..];
            break;
        }
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    format!("{host}{}", rest[end..].trim_end_matches('/'))
}

fn without_line(value: &str) -> &str {
    let bare = value.trim_end_matches(|ch: char| ch.is_ascii_digit());
    if bare.len() < value.len() { bare.strip_suffix(':').unwrap_or(value) } else { value }
}

fn names_a_place(word: &str) -> bool {
    let word = without_line(word);
    word.contains(['/', '\\'])
        || word.to_ascii_lowercase().starts_with("www.")
        || word.rsplit_once('.').is_some_and(|(before, ending)| {
            !before.is_empty() && (2..=8).contains(&ending.len()) && ending.chars().all(|ch| ch.is_ascii_alphabetic())
        })
}

fn goes_where_it_says(word: &str, target: &str) -> bool {
    let (word, there) = (address(word), address(target));
    if word == there {
        return true;
    }
    let host = there.split(['/', '?', '#']).next().unwrap_or_default();
    if !word.contains('/') && word == host {
        return true;
    }
    if target.contains("://") {
        return false;
    }
    let path = there.split(['?', '#']).next().unwrap_or_default();
    let path = without_line(path).trim_start_matches("./").to_ascii_lowercase();
    let word = without_line(&word).trim_start_matches("./").to_ascii_lowercase();
    path == word || path.ends_with(&format!("/{word}"))
}

fn disguised(target: &str) -> bool {
    let web = ["http://", "https://"].iter().any(|scheme| target.to_ascii_lowercase().starts_with(scheme));
    let host = address(target);
    let host = host.split(['/', '?', '#']).next().unwrap_or_default();
    web && (host.contains('@') || !host.is_ascii() || host.contains("xn--"))
}

fn misleading(text: &str, target: &str) -> bool {
    let mut places = text.split_whitespace().map(|word| word.trim_matches(AROUND)).filter(|word| names_a_place(word));
    disguised(target) || places.any(|word| !goes_where_it_says(word, target))
}

pub fn links(source: &str) -> Vec<Link> {
    let mut found: Vec<Link> = Vec::new();
    for (at, _) in source.match_indices("](") {
        let Some(text) = text_before(&source[..at]) else { continue };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let target = target_after(&source[at + 2..]).to_owned();
        let link = Link { misleading: misleading(&text, &target), text, target };
        if !link.target.is_empty() && !found.contains(&link) {
            found.push(link);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flagged(source: &str) -> Vec<bool> {
        links(source).iter().map(|link| link.misleading).collect()
    }

    #[test]
    fn every_inline_link_is_found_with_where_it_goes() {
        let source = "看 [文档](https://a.dev/x_(y) \"t\")、![图](<b c.png>) 和 [[1]](\n  c.md)，[a](d.md)[a](d.md)";
        let found: Vec<(String, String)> = links(source).into_iter().map(|link| (link.text, link.target)).collect();
        let expected = [("文档", "https://a.dev/x_(y)"), ("图", "b c.png"), ("[1]", "c.md"), ("a", "d.md")];
        assert_eq!(found, expected.map(|(text, target)| (text.to_owned(), target.to_owned())));
        assert!(links("a](b) [c] (d) [e]()").is_empty());
    }

    #[test]
    fn words_that_name_another_place_are_flagged() {
        for honest in [
            "[官网](https://example.com)",
            "[example.com](https://www.example.com/docs)",
            "[https://example.com/a](https://example.com/a/)",
            "[**main.rs:42**](src/main.rs#L42)",
            "[src/lib.rs](./src/lib.rs)",
            "[me@example.com](mailto:me@example.com)",
            "[版本 1.2](https://example.com/v)",
        ] {
            assert_eq!(flagged(honest), [false], "{honest}");
        }
        for trap in [
            "[example.com](https://evil.test)",
            "[看 example.com 的说明](https://evil.test/example.com)",
            "[https://example.com/a](https://example.com/b)",
            "[example.com](https://example.com@evil.test)",
            "[官网](https://example.com@evil.test)",
            "[官网](https://exаmple.com)",
            "[`main.rs`](src/other.rs)",
            "[example.com](example.com.sh)",
        ] {
            assert_eq!(flagged(trap), [true], "{trap}");
        }
    }
}
