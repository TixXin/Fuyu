use serde::Deserialize;
use serde_json::Value;

const TEXT_LIMIT: usize = 6_000;
const LONG_SPACES: &str = "        ";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Body {
    pub session_id: String,
    pub hook_event_name: String,
    pub cwd: String,
    pub prompt: String,
    pub tool_name: String,
    pub tool_input: Value,
    pub message: String,
    pub source: String,
    pub agent_id: Option<String>,
    pub permission_suggestions: Value,
}

impl Body {
    pub fn read(text: &str) -> Option<Body> {
        serde_json::from_str(text).ok()
    }
}

fn unseen(ch: char) -> bool {
    (ch.is_control() && ch != '\n' && ch != '\t')
        || matches!(
            u32::from(ch),
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F..=0x1160
                | 0x17B4..=0x17B5
                | 0x180B..=0x180F
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x206F
                | 0x2800
                | 0x3164
                | 0xFE00..=0xFE0E
                | 0xFEFF
                | 0xFFA0
                | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE007F
                | 0xE0100..=0xE01EF
        )
}

pub fn readable(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(LONG_SPACES) && !text.chars().any(|ch| ch == '\n' || ch == '\t' || unseen(ch))
}

pub fn shown(text: &str) -> String {
    text.chars()
        .map(|ch| if unseen(ch) { format!("\\u{{{:x}}}", u32::from(ch)) } else { ch.to_string() })
        .collect()
}

pub fn cut(text: &str, limit: usize) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((end, _)) => (format!("{}…", &text[..end]), true),
        None => (text.to_owned(), false),
    }
}

pub fn first_line(text: &str, limit: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    cut(&shown(line), limit).0
}

pub fn folder_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path)
}

pub fn tool_text(tool: &str, input: &Value) -> String {
    let field = |key: &str| input[key].as_str().filter(|text| !text.is_empty());
    let main = match tool {
        "Bash" | "PowerShell" => field("command").map(str::to_owned),
        "ExitPlanMode" => field("plan").map(str::to_owned),
        "Edit" => field("file_path").map(|path| {
            let (before, after) = (field("old_string").unwrap_or_default(), field("new_string").unwrap_or_default());
            format!("{path}\n- {before}\n+ {after}")
        }),
        "Write" => field("file_path").map(|path| format!("{path}\n{}", field("content").unwrap_or_default())),
        _ => ["command", "file_path", "path", "url", "query", "pattern"].iter().find_map(|key| field(key)).map(str::to_owned),
    };
    let text = main.unwrap_or_else(|| if input.is_null() { String::new() } else { input.to_string() });
    shown(&text)
}

pub fn card_text(text: &str) -> (String, bool) {
    cut(text, TEXT_LIMIT)
}
