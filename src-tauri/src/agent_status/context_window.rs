const STANDARD_WINDOW: u64 = 200_000;
const LONG_WINDOW: u64 = 1_000_000;
const CODEX_BASELINE_TOKENS: u64 = 12_000;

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
}
