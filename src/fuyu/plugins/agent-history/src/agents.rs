pub const KNOWN_PROVIDERS: [(&str, &str); 21] = [
    ("codex", "Codex"),
    ("claudeCode", "Claude Code"),
    ("workbuddy", "WorkBuddy"),
    ("antigravity", "Antigravity"),
    ("dsh", "DeepSeek Harness"),
    ("opencode", "opencode"),
    ("qoder", "Qoder"),
    ("codebuddy", "CodeBuddy"),
    ("qwen", "Qwen Code"),
    ("trae", "TRAE"),
    ("traeCn", "TRAE CN"),
    ("zcode", "ZCode"),
    ("kimiCode", "Kimi Code"),
    ("mimo", "MiMo Code"),
    ("grok", "Grok CLI"),
    ("copilot", "GitHub Copilot CLI"),
    ("droid", "Droid"),
    ("pi", "pi"),
    ("cursor", "Cursor"),
    ("doubao", "Doubao"),
    ("hermes", "Hermes"),
];

pub fn provider_label(provider: &str) -> &str {
    KNOWN_PROVIDERS
        .iter()
        .find(|(id, _)| *id == provider)
        .map_or(provider, |(_, name)| *name)
}

pub fn record_label(record: &crate::model::Record) -> &str {
    if record.provider_name.is_empty() { provider_label(&record.provider) } else { &record.provider_name }
}
