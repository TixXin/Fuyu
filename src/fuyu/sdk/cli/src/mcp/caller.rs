use serde_json::Value;

const SOURCE: &str = "mcp";
const LONGEST_SOURCE: usize = 32;
const LONGEST_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub source: String,
    pub name: String,
}

impl Default for Caller {
    fn default() -> Self {
        Self { source: SOURCE.to_owned(), name: "MCP".to_owned() }
    }
}

impl Caller {
    pub fn introduced(info: Option<&Value>) -> Self {
        let word = |name: &str| info.and_then(|info| info.get(name)).and_then(Value::as_str);
        let id = word("name").unwrap_or_default();
        let source: String = [SOURCE, &slug(id)].join("-").chars().take(LONGEST_SOURCE).collect();
        let shown = word("title").filter(|title| !title.trim().is_empty()).unwrap_or(id).trim();
        let name = if shown.is_empty() { Self::default().name } else { shown.chars().take(LONGEST_NAME).collect() };
        Self { source: source.trim_end_matches('-').to_owned(), name }
    }
}

fn slug(text: &str) -> String {
    let mut slug = String::new();
    for one in text.chars().flat_map(char::to_lowercase) {
        if one.is_ascii_lowercase() || one.is_ascii_digit() {
            slug.push(one);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_caller_goes_by_what_it_says_of_itself() {
        let caller = |info: Value| Caller::introduced(Some(&info));
        let of = |source: &str, name: &str| Caller { source: source.into(), name: name.into() };
        assert_eq!(caller(json!({ "name": "claude-code", "version": "2.1" })), of("mcp-claude-code", "claude-code"));
        assert_eq!(caller(json!({ "name": "codex-mcp-client", "title": "Codex" })), of("mcp-codex-mcp-client", "Codex"));
        assert_eq!(caller(json!({ "name": "Cursor (VS Code) 1.0", "title": " " })), of("mcp-cursor-vs-code-1-0", "Cursor (VS Code) 1.0"));
        let long = caller(json!({ "name": "A Very Long Client Name That Goes On And On And On" }));
        assert_eq!((long.source.as_str(), long.name.chars().count()), ("mcp-a-very-long-client-name-that", 40));
        assert_eq!(caller(json!({ "name": "!!!" })), of("mcp", "!!!"));
        assert_eq!(caller(json!({ "name": 1 })), Caller::default());
        assert_eq!(Caller::introduced(None), Caller::default());
    }
}
