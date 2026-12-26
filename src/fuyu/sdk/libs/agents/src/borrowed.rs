//! Grok also runs the hooks in Claude Code's settings, so its calls arrive as Claude Code's.

use fuyu_system_relay::Ancestor;
use serde_json::Value;

/// Whether a call of `agent`'s hooks was made by another agent, so the plugin of `agent` leaves it.
pub fn borrowed(agent: &str, body: &str, ancestors: &[Ancestor]) -> bool {
    if agent != "claudeCode" {
        return false;
    }
    let Ok(body) = serde_json::from_str::<Value>(body) else { return false };
    if body.get("sessionId").is_some() || body.get("toolName").is_some() {
        return true;
    }
    let transcript = body["transcript_path"].as_str().unwrap_or_default().replace('\\', "/");
    if transcript.contains("/.grok/") {
        return true;
    }
    if transcript.contains("/.claude/projects/") {
        return false;
    }
    let nearest = ancestors.iter().find_map(|one| {
        let name = one.name.to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "claude" => Some(false),
            "grok" => Some(true),
            _ => None,
        }
    });
    nearest.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use fuyu_system_relay::Ancestor;

    use super::borrowed;

    fn above(names: &[&str]) -> Vec<Ancestor> {
        names.iter().map(|name| Ancestor { name: (*name).to_owned(), ..Ancestor::default() }).collect()
    }

    #[test]
    fn a_call_in_another_agents_words_is_not_claude_codes() {
        for body in [
            r#"{"sessionId":"s","hook_event_name":"Stop"}"#,
            r#"{"session_id":"s","toolName":"x"}"#,
            r#"{"session_id":"s","transcript_path":"C:\\Users\\me\\.grok\\sessions\\s\\updates.jsonl"}"#,
        ] {
            assert!(borrowed("claudeCode", body, &[]), "{body}");
            assert!(!borrowed("grok", body, &[]), "{body}");
        }
    }

    #[test]
    fn a_call_from_below_grok_is_left_unless_claude_code_is_nearer() {
        let body = r#"{"session_id":"s","hook_event_name":"Stop"}"#;
        assert!(borrowed("claudeCode", body, &above(&["powershell.exe", "grok.exe", "cmd.exe"])));
        assert!(borrowed("claudeCode", body, &above(&["sh", "grok"])));
        assert!(!borrowed("claudeCode", body, &above(&["bash.exe", "claude.exe", "bash.exe", "grok.exe"])));
        assert!(!borrowed("claudeCode", body, &above(&["bash.exe", "node.exe"])));
        let own = r#"{"session_id":"s","transcript_path":"/Users/me/.claude/projects/p/s.jsonl"}"#;
        assert!(!borrowed("claudeCode", own, &above(&["node", "zsh", "grok"])));
    }
}
