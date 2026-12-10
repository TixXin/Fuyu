const STANDARD_WINDOW: u64 = 200_000;
const LONG_WINDOW: u64 = 1_000_000;
const ANTIGRAVITY_GEMINI_WINDOW: u64 = 1_048_576;
const CODEX_BASELINE_TOKENS: u64 = 12_000;
const EFFORT_TAGS: [&str; 7] = ["minimal", "low", "medium", "high", "xhigh", "max", "thinking"];

pub(super) fn claude_window(model: &str) -> Option<u64> {
    let name = model.rsplit('/').next().unwrap_or(model);
    if name.ends_with("[1m]") {
        return Some(LONG_WINDOW);
    }
    let mut parts = name.split_once("claude-")?.1.split('-');
    let family = parts.next()?;
    let numbers: Vec<u32> = parts.map_while(|part| part.parse().ok().filter(|_| part.len() <= 2)).collect();
    let version = (*numbers.first()?, numbers.get(1).copied().unwrap_or(0));
    let long = match family {
        "fable" | "mythos" => true,
        "opus" | "sonnet" => version >= (4, 6),
        "haiku" => version >= (5, 0),
        _ => return None,
    };
    Some(if long { LONG_WINDOW } else { STANDARD_WINDOW })
}

pub(super) fn claude_percent(tokens: u64, window: u64) -> Option<u8> {
    if window == 0 || tokens > window {
        return None;
    }
    Some(rounded_percent(tokens, window))
}

pub(super) fn codex_percent(tokens: u64, window: u64) -> Option<u8> {
    let effective = window.checked_sub(CODEX_BASELINE_TOKENS).filter(|effective| *effective > 0)?;
    let used = tokens.saturating_sub(CODEX_BASELINE_TOKENS).min(effective);
    Some(100 - rounded_percent(effective - used, effective))
}

pub(super) fn antigravity_window(model: &str) -> Option<u64> {
    let normalized = normalize_antigravity_model(model);
    if normalized.contains("claude-") {
        return claude_window(&normalized);
    }
    let rest = normalized.strip_prefix("gemini-")?;
    let numbers: Vec<u32> = rest
        .split('-')
        .map_while(|part| part.parse().ok().filter(|_| part.len() <= 2))
        .collect();
    let version = (*numbers.first()?, numbers.get(1).copied().unwrap_or(0));
    (version >= (2, 5)).then_some(ANTIGRAVITY_GEMINI_WINDOW)
}

pub(super) fn antigravity_percent(tokens: u64, window: u64) -> Option<u8> {
    claude_percent(tokens, window)
}

fn normalize_antigravity_model(model: &str) -> String {
    let mut name = model.rsplit('/').next().unwrap_or(model).trim();
    loop {
        if let Some((base, tag)) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
            if EFFORT_TAGS.iter().any(|known| known.eq_ignore_ascii_case(tag.trim())) {
                name = base.trim();
                continue;
            }
        }
        if !name.contains(' ') {
            if let Some((base, tag)) = name.rsplit_once('-') {
                if EFFORT_TAGS.iter().any(|known| known.eq_ignore_ascii_case(tag)) {
                    name = base;
                    continue;
                }
            }
        }
        break;
    }
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_whitespace() || ch == '.' || ch == '-' {
            if !prev_dash && !out.is_empty() {
                out.push('-');
                prev_dash = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        }
    }
    if out.ends_with('-') {
        out.pop();
    }
    out
}

fn rounded_percent(part: u64, whole: u64) -> u8 {
    ((part as f64 / whole as f64) * 100.0).round().clamp(0.0, 100.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_models_map_to_their_context_window() {
        assert_eq!(claude_window("claude-opus-5-5"), Some(LONG_WINDOW));
        assert_eq!(claude_window("claude-fable-5-2"), Some(LONG_WINDOW));
        assert_eq!(claude_window("claude-sonnet-4-6"), Some(LONG_WINDOW));
        assert_eq!(claude_window("us.anthropic.claude-opus-4-6-v1"), Some(LONG_WINDOW));
        assert_eq!(claude_window("claude-haiku-5-5"), Some(LONG_WINDOW));
        assert_eq!(claude_window("claude-haiku-4-5-20251001"), Some(STANDARD_WINDOW));
        assert_eq!(claude_window("claude-sonnet-4-5-20250929"), Some(STANDARD_WINDOW));
        assert_eq!(claude_window("claude-opus-4-20250514"), Some(STANDARD_WINDOW));
        assert_eq!(claude_window("claude-sonnet-4-5[1m]"), Some(LONG_WINDOW));
        assert_eq!(claude_window("glm-4.6"), None);
        assert_eq!(claude_window("claude-3-5-sonnet-20241022"), None);
    }

    #[test]
    fn claude_percent_matches_the_status_line() {
        assert_eq!(claude_percent(139_960, 1_000_000), Some(14));
        assert_eq!(claude_percent(250_000, 200_000), None);
        assert_eq!(claude_percent(10, 0), None);
    }

    #[test]
    fn codex_percent_leaves_out_the_baseline_like_codex_does() {
        assert_eq!(codex_percent(46_656, 828_400), Some(4));
        assert_eq!(codex_percent(5_000, 272_000), Some(0));
        assert_eq!(codex_percent(300_000, 272_000), Some(100));
        assert_eq!(codex_percent(5_000, 12_000), None);
    }

    #[test]
    fn antigravity_models_map_to_their_context_window() {
        assert_eq!(antigravity_window("gemini-4-neon-high"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("gemini-4-neon-xhigh"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("gemini-4-carbon-medium"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("gemini-4-hydrogen-tiered-high"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("Gemini 4 Argon (Medium)"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("gemini-3.8-flash-low"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("Gemini 3.1 Pro (High)"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("gemini-2.5-pro"), Some(ANTIGRAVITY_GEMINI_WINDOW));
        assert_eq!(antigravity_window("claude-opus-5-5-high"), Some(LONG_WINDOW));
        assert_eq!(antigravity_window("Claude Sonnet 5.5 (thinking)"), Some(LONG_WINDOW));
        assert_eq!(antigravity_window("claude-sonnet-4-6"), Some(LONG_WINDOW));
        assert_eq!(antigravity_window("Claude Sonnet 4.5 (High)"), Some(STANDARD_WINDOW));
        assert_eq!(antigravity_window("gemini"), None);
        assert_eq!(antigravity_window("gemini-pro-orchestrator-neon"), None);
        assert_eq!(antigravity_window("Orchestrator (Neon)"), None);
        assert_eq!(antigravity_window("MODEL_PLACEHOLDER_M427"), None);
        assert_eq!(antigravity_window("gpt-5"), None);
        assert_eq!(antigravity_percent(512_000, ANTIGRAVITY_GEMINI_WINDOW), Some(49));
        assert_eq!(antigravity_percent(28_847, ANTIGRAVITY_GEMINI_WINDOW), Some(3));
        assert_eq!(antigravity_percent(1_200_000, ANTIGRAVITY_GEMINI_WINDOW), None);
    }
}
