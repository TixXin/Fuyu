use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

const LONG_SPACES: &str = "        ";
const INJECTED: [&str; 4] = ["task-notification", "system-reminder", "side-sessions-event", "ci-monitor-event"];
const RELAYED: [&str; 2] = ["<cross-session-message", "Another Claude session sent a message"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyMarker {
    YourTurn,
    Background,
    Done,
}

pub fn reply_marker(text: &str) -> Option<ReplyMarker> {
    let trimmed = text.trim_end();
    let last = match trimmed.rfind('\n') {
        Some(index) => &trimmed[index + 1..],
        None => trimmed,
    };
    match last.trim().trim_end_matches('\u{FE0E}').trim_end_matches('\u{FE0F}') {
        "↩" => Some(ReplyMarker::YourTurn),
        "⋯" => Some(ReplyMarker::Background),
        "✓" => Some(ReplyMarker::Done),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Body {
    pub session_id: String,
    pub hook_event_name: String,
    pub cwd: String,
    #[serde(deserialize_with = "or_empty")]
    pub transcript_path: String,
    pub prompt: String,
    pub tool_name: String,
    pub tool_input: Value,
    pub message: String,
    pub source: String,
    pub agent_id: Option<String>,
    pub agent_type: String,
    pub permission_suggestions: Value,
    pub background_tasks: Option<Vec<Value>>,
    pub session_crons: Vec<Value>,
    #[serde(deserialize_with = "or_empty")]
    pub last_assistant_message: String,
    /// The name the agent gives the conversation; a [`Harness::body`](crate::Harness::body) fills it.
    pub given_title: String,
}

fn or_empty<'de, D: Deserializer<'de>>(told: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(told)?.unwrap_or_default())
}

impl Body {
    pub fn read(text: &str) -> Option<Body> {
        serde_json::from_str(text).ok()
    }

    /// The same from an object that was already read, such as [`renamed`] gives.
    pub fn of(object: Map<String, Value>) -> Option<Body> {
        Self::read(&Value::Object(object).to_string())
    }

    pub fn reply_marker(&self) -> Option<ReplyMarker> {
        reply_marker(&self.last_assistant_message)
    }

    pub fn your_turn(&self) -> bool {
        self.reply_marker() == Some(ReplyMarker::YourTurn)
    }

    pub fn waits_for_itself(&self) -> bool {
        match self.reply_marker() {
            Some(ReplyMarker::Done | ReplyMarker::YourTurn) => false,
            marker => {
                let marked = marker == Some(ReplyMarker::Background);
                match &self.background_tasks {
                    Some(tasks) => tasks.iter().any(|task| task["status"] == "running") || (marked && !self.session_crons.is_empty()),
                    None => marked,
                }
            }
        }
    }
}

/// The object of a hook call with another agent's field names given the names of [`Body`]; a
/// name that is already there stays.
pub fn renamed(text: &str, names: &[(&str, &str)]) -> Option<Map<String, Value>> {
    let Value::Object(mut object) = serde_json::from_str(text).ok()? else { return None };
    for (theirs, ours) in names {
        if !object.contains_key(*ours)
            && let Some(value) = object.get(*theirs).cloned()
        {
            object.insert((*ours).to_owned(), value);
        }
    }
    Some(object)
}

pub fn typed(prompt: &str) -> String {
    let typed = INJECTED.iter().fold(prompt.to_owned(), |text, tag| without(&text, tag));
    if RELAYED.iter().any(|start| typed.trim_start().starts_with(start)) { String::new() } else { typed }
}

fn without(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        if !after.starts_with(['>', ' ', '\n']) {
            kept.push_str(&rest[..start + open.len()]);
            rest = after;
            continue;
        }
        kept.push_str(&rest[..start]);
        rest = after.find(&close).map_or("", |end| &after[end + close.len()..]);
    }
    kept.push_str(rest);
    kept
}

/// A line of Markdown as people read it: no marks, and of a link only its words.
pub fn plain(line: &str) -> String {
    unlinked(line.trim().trim_start_matches(['#', '>', '-', '*', ' '])).replace("**", "").replace('`', "")
}

fn unlinked(line: &str) -> String {
    let mut told = String::new();
    let mut rest = line;
    while let Some(middle) = rest.find("](") {
        let (Some(start), Some(end)) = (rest[..middle].rfind('['), rest[middle..].find(')')) else {
            told.push_str(&rest[..middle + 2]);
            rest = &rest[middle + 2..];
            continue;
        };
        told.push_str(rest[..start].trim_end_matches('!'));
        told.push_str(&rest[start + 1..middle]);
        rest = &rest[middle + end + 1..];
    }
    told.push_str(rest);
    told
}

/// The folder a conversation belongs to. Claude Code names the folder of a record after the
/// project, so a `cd` into a folder below it, or away from it, does not move the conversation.
pub fn root_of(cwd: &str, record: &str, known: &str) -> String {
    let named = |path: &str| path.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' }).collect::<String>();
    let Some(project) = record.rsplit(['/', '\\']).nth(1).filter(|name| !name.is_empty()) else { return cwd.to_owned() };
    if !known.is_empty() && named(known) == project {
        return known.to_owned();
    }
    let mut folder = cwd.trim_end_matches(['/', '\\']);
    loop {
        if named(folder) == project {
            return folder.to_owned();
        }
        match folder.rfind(['/', '\\']) {
            Some(at) if at > 0 => folder = &folder[..at],
            _ => return cwd.to_owned(),
        }
    }
}

/// What an answer comes down to: its last line when it ends by asking the user, else its first.
pub fn gist(reply: &str) -> String {
    let lines: Vec<&str> = reply.lines().filter(|line| !line.trim().is_empty()).collect();
    let line = match lines.as_slice() {
        [.., asks, _] if reply_marker(reply) == Some(ReplyMarker::YourTurn) => asks,
        [first, ..] => first,
        [] => "",
    };
    plain(line)
}

/// What the agent says its turn comes down to, from the call it makes for it: what it asks the user,
/// else its summary; empty when `tool` is not that call.
pub fn closing(tool: &str, input: &Value) -> String {
    if !tool.ends_with("wrap_up") {
        return String::new();
    }
    let told = ["ask", "recap"].iter().find_map(|key| input[*key].as_str().filter(|text| !text.trim().is_empty()));
    plain(&told.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The sentence of a summary that speaks to the user, the last one when there are more; all of it
/// when none does.
pub fn to_the_user(summary: &str) -> &str {
    let names_them = |word: &str| matches!(word, "you" | "your" | "You" | "Your");
    let mut sentences = summary.split_inclusive(['。', '！', '？', '；', '!', '?']).map(str::trim);
    sentences.rfind(|one| one.contains('你') || one.split(|ch: char| !ch.is_alphanumeric()).any(names_them)).unwrap_or(summary)
}

pub fn one_line(text: &str) -> String {
    let mut joined = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if joined.ends_with('\\') {
            joined.pop();
            joined.truncate(joined.trim_end().len());
            joined.push(' ');
        } else if joined.ends_with(['&', '|', ';', '{', '(']) {
            joined.push(' ');
        } else if !joined.is_empty() {
            joined.push_str("; ");
        }
        joined.push_str(line);
    }
    joined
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
    text.chars().map(|ch| if unseen(ch) { format!("\\u{{{:x}}}", u32::from(ch)) } else { ch.to_string() }).collect()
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

/// The input of an edit names the texts in Claude Code's words; with other names all of it is shown.
pub fn replaces(input: &Value) -> bool {
    input["old_string"].is_string() && input["new_string"].is_string()
}

pub fn tool_text(tool: &str, input: &Value) -> String {
    let field = |key: &str| input[key].as_str().filter(|text| !text.is_empty());
    let main = match tool {
        "Bash" | "PowerShell" => field("command").map(str::to_owned),
        "ExitPlanMode" => field("plan").map(str::to_owned),
        "Edit" => field("file_path").filter(|_| replaces(input)).map(|path| {
            let (before, after) = (field("old_string").unwrap_or_default(), field("new_string").unwrap_or_default());
            format!("{path}\n- {before}\n+ {after}")
        }),
        "Write" => {
            let written = field("file_path").filter(|_| input["content"].is_string());
            written.map(|path| format!("{path}\n{}", field("content").unwrap_or_default()))
        }
        _ => ["command", "file_path", "path", "url", "query", "pattern"].iter().find_map(|key| field(key)).map(str::to_owned),
    };
    let text = main.unwrap_or_else(|| if input.is_null() { String::new() } else { input.to_string() });
    shown(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_markdown_reads_as_words() {
        let told = "**有，而且不是猜测，Tibo（[@thsottiaux](https://x.com/thsottiaux)）说 `1pm`**";
        assert_eq!(plain(told), "有，而且不是猜测，Tibo（@thsottiaux）说 1pm");
        assert_eq!(plain("- ![图](a.png) 和 [一个没写完的](链接"), "图 和 [一个没写完的](链接");
        assert_eq!(plain("a](b [c](d) e]("), "a](b c e](");
    }

    #[test]
    fn a_conversation_stays_in_its_project_wherever_the_shell_goes() {
        let record = "/Users/me/.claude/projects/-Users-me-my-app/1.jsonl";
        assert_eq!(root_of("/Users/me/my_app/src/ui", record, ""), "/Users/me/my_app");
        assert_eq!(root_of("/tmp", record, "/Users/me/my_app"), "/Users/me/my_app");
        assert_eq!(root_of("/tmp", record, ""), "/tmp");
        assert_eq!(root_of("C:\\work\\app\\src", "C:/u/projects/C--work-app/1.jsonl", ""), "C:\\work\\app");
        assert_eq!(root_of("/work/app", "", "/work"), "/work/app");
    }

    #[test]
    fn recognizes_only_a_standalone_trailing_reply_marker() {
        assert_eq!(reply_marker("Which one?\n\n↩"), Some(ReplyMarker::YourTurn));
        assert_eq!(reply_marker("Which one?\n  ↩\u{FE0F} \n"), Some(ReplyMarker::YourTurn));
        assert_eq!(reply_marker("Started the build.\r\n⋯\r\n"), Some(ReplyMarker::Background));
        assert_eq!(reply_marker("Done.\n  ✓\u{FE0E} "), Some(ReplyMarker::Done));
        assert_eq!(reply_marker("✓"), Some(ReplyMarker::Done));
        assert_eq!(reply_marker("Tests ✓"), None);
        assert_eq!(reply_marker("Tests ↩"), None);
        assert_eq!(reply_marker("↩\nmore text"), None);
        assert_eq!(reply_marker("`↩`"), None);
        assert_eq!(reply_marker(""), None);
    }
}
