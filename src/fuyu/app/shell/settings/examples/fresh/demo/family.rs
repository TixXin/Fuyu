use super::*;

pub(super) fn agents() -> Vec<Card> {
    let part = |id: &str, title: Words, summary: Words, status: Status| Card {
        icon: Some("bot".into()),
        categories: vec!["ai".into()],
        part_of: Some("demo/agents".into()),
        ..card(id, title, summary, status)
    };
    let head = Card {
        part_of: None,
        ..part(
            "demo/agents",
            words("AI 会话", "AI sessions"),
            words("各家 AI 代理的会话、审批和提问都在这里", "The sessions, approvals and questions of every AI agent"),
            Status::Running,
        )
    };
    let sees = |zh: &str, en: &str| words(&format!("把 {zh} 的会话接进来"), &format!("Brings in the sessions of {en}"));
    let mut other = part("@someone/agent-aider", words("Aider", "Aider"), sees("Aider", "Aider"), Status::Running);
    other.official = false;
    vec![
        head,
        part("demo/agent-notices", words("会话提醒", "Agent notices"), words("做完、出错或等你时弹提醒", "Banners when a session finishes, fails or waits"), Status::Running),
        part("demo/agent-history", words("会话历史", "Session history"), words("按天回看几天前的会话", "Browse the sessions of past days"), Status::Idle),
        part("demo/agent-claude", words("Claude Code", "Claude Code"), sees("Claude Code", "Claude Code"), Status::Running),
        part("demo/agent-codex", words("Codex", "Codex"), sees("Codex", "Codex"), Status::Running),
        part("demo/agent-kimi", words("Kimi Code", "Kimi Code"), sees("Kimi Code", "Kimi Code"), Status::NotNeeded),
        other,
    ]
}
