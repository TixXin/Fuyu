use crate::hook::first_line;

const LOOKS_AT: usize = 200;
const STOCK: [&str; 38] = [
    "你的角色", "角色", "角色设定", "背景", "背景信息", "项目背景", "任务背景", "上下文", "说明", "要求", "指令", "简介", "概述", "系统提示", "系统提示词", "提示词", "目标", "任务", "任务说明",
    "role", "your role", "persona", "background", "context", "overview", "introduction", "instruction", "instructions", "system", "system prompt", "prompt", "task", "your task", "goal", "goals", "objective", "objectives", "requirements",
];
const ASKS: [&str; 10] = ["任务", "任务说明", "目标", "task", "your task", "goal", "goals", "objective", "objectives", "本次任务"];
const PERSONAS: [&str; 16] = [
    "你是一个", "你是一名", "你是一位", "你是资深", "你是专业", "你现在是一", "你将扮演", "你扮演", "请扮演", "请你扮演", "you are a ", "you are an ", "you are the ", "act as ", "your role is ", "you will act as ",
];

/// What a conversation is called from its first prompt: the first line that says what is asked,
/// without Markdown signs, past openings such as "# Your role".
pub fn headline(prompt: &str, limit: usize) -> String {
    let lines: Vec<&str> = prompt
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("```"))
        .map(bare)
        .filter(|line| line.chars().any(char::is_alphanumeric))
        .take(LOOKS_AT)
        .collect();
    let Some(&first) = lines.first() else { return first_line(prompt, limit) };
    let first_past = |skip: fn(&str) -> bool| lines.iter().copied().find(|line| !skip(line));
    let chosen = if is_opening(first) {
        asked(&lines).or_else(|| first_past(is_opening)).or_else(|| first_past(is_stock)).unwrap_or(first)
    } else {
        first
    };
    first_line(&unmarked(chosen), limit)
}

fn asked<'a>(lines: &[&'a str]) -> Option<&'a str> {
    lines.iter().enumerate().find_map(|(at, &line)| {
        let (label, rest) = line.split_once(['：', ':']).unwrap_or((line, ""));
        if !is_one_of(label, &ASKS) {
            return None;
        }
        let rest = rest.trim().trim_start_matches("**").trim();
        if rest.is_empty() { lines.get(at + 1).copied().filter(|next| !is_opening(next)) } else { Some(rest) }
    })
}

fn bare(line: &str) -> &str {
    let mut rest = line;
    loop {
        let without = rest.trim_start_matches(['#', '>']);
        let next = if without.len() < rest.len() && without.starts_with(char::is_whitespace) {
            without
        } else {
            ["- ", "* ", "+ "].iter().find_map(|sign| rest.strip_prefix(sign)).unwrap_or(rest)
        };
        if next.len() == rest.len() {
            return rest;
        }
        rest = next.trim_start();
    }
}

fn unmarked(line: &str) -> String {
    match line.strip_prefix("**").and_then(|rest| rest.split_once("**")) {
        Some((bold, rest)) => format!("{bold}{rest}"),
        None => line.to_owned(),
    }
}

fn is_opening(line: &str) -> bool {
    is_stock(line) || is_persona(line)
}

fn is_stock(line: &str) -> bool {
    is_one_of(line, &STOCK)
}

fn is_persona(line: &str) -> bool {
    let line = line.to_lowercase();
    PERSONAS.iter().any(|start| line.starts_with(start)) && !line.ends_with(['?', '？'])
}

fn is_one_of(line: &str, known: &[&str]) -> bool {
    let word = line.trim_matches(|ch: char| ch.is_whitespace() || "*_#<>/[]【】:：".contains(ch)).to_lowercase();
    known.contains(&word.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_prompt_is_called_by_its_first_line() {
        for (prompt, name) in [
            ("修一下登录\n细节", "修一下登录"),
            ("\n  ## 修一下登录  \n细节", "修一下登录"),
            ("- **登录** 又坏了", "登录 又坏了"),
            ("#506 怎么回事", "#506 怎么回事"),
            ("你是不是改错了？\n看日志", "你是不是改错了？"),
            ("任务栏不见了", "任务栏不见了"),
            ("You are a genius?", "You are a genius?"),
            ("???", "???"),
            ("", ""),
        ] {
            assert_eq!(headline(prompt, 60), name, "{prompt}");
        }
    }

    #[test]
    fn openings_that_every_prompt_shares_are_passed_over() {
        for (prompt, name) in [
            ("# 你的角色\n\n你是资深工程师。\n\n# 先读\n1. AGENTS.md\n# 任务：修设置窗口\n范围", "修设置窗口"),
            ("# Role\nYou are a careful reviewer.\n\n## Task\nReview the login change", "Review the login change"),
            ("<role>\nYou are an expert.\n</role>\nFix the tray icon", "Fix the tray icon"),
            ("**背景**：\n登录页改版了", "登录页改版了"),
            ("你是一名资深工程师\n帮我修登录", "帮我修登录"),
            ("你是一名资深工程师，帮我修登录", "你是一名资深工程师，帮我修登录"),
            ("# 你的角色", "你的角色"),
        ] {
            assert_eq!(headline(prompt, 60), name, "{prompt}");
        }
    }

    #[test]
    fn a_long_line_is_cut() {
        assert_eq!(headline(&format!("# {}", "字".repeat(80)), 60), format!("{}…", "字".repeat(60)));
    }
}
