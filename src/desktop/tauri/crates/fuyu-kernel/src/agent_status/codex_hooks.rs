use std::{fs, path::Path};

use super::uninstall::write_or_remove;
#[cfg(windows)]
use super::system_programs::SystemPrograms;
use super::{
    claude_hooks::APPROVAL_HOOK_TIMEOUT_SECONDS, write_text_file, AGENT_APPROVAL_SCRIPT_FILE_NAME,
    AGENT_RUNNING_NOTIFICATION_ARG, AGENT_SESSION_SCRIPT_FILE_NAME,
};

pub const ISLAND_HOOK_BLOCK_BEGIN: &str = "# BEGIN Fuyu Agent Status Hooks";
pub const ISLAND_HOOK_BLOCK_END: &str = "# END Fuyu Agent Status Hooks";
const HOOK_EVENTS: [&str; 5] = ["UserPromptSubmit", "Stop", "SessionStart", "SessionEnd", "PermissionRequest"];
#[cfg(windows)]
const MARKER_HOOK_TIMEOUTS: (u32, u32) = (5, 5);
#[cfg(not(windows))]
const MARKER_HOOK_TIMEOUTS: (u32, u32) = (1, 2);
const LEGACY_HOOK_BLOCK: (&str, &str) = ("# BEGIN FocuSD Agent Status Hooks", "# END FocuSD Agent Status Hooks");

pub fn install_codex_status_hooks(
    config_path: &Path,
    running_script_path: &Path,
    status_script_path: &Path,
    async_session_start: bool,
) -> Result<(), String> {
    let original = match fs::read_to_string(config_path) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Failed to read Codex config.toml: {error}")),
    };
    let content = original.as_deref().unwrap_or_default();
    let trust = codex_hook_trust_in_block(content);
    let block = with_codex_hook_trust(
        build_codex_hook_block(running_script_path, status_script_path, async_session_start),
        &trust,
    );
    let cleaned = remove_managed_codex_hook_block(content);
    let next = append_hook_block(&cleaned, &block, newline_of(content));
    if refuses_hook_tables(&cleaned) {
        if cleaned != content {
            write_text_file(config_path, &cleaned)?;
        }
        return Err("Codex config.toml writes hooks as an inline table or array, and TOML does not allow [[hooks.*]] tables next to it. Move them to [[hooks.<event>]] tables first".to_string());
    }
    if original.as_deref() == Some(next.as_str()) {
        return Ok(());
    }
    write_text_file(config_path, &next)
}

pub fn uninstall_codex_status_hooks(config_path: &Path) -> Result<(), String> {
    let content = match fs::read_to_string(config_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Failed to read Codex config.toml: {error}")),
    };
    let cleaned = remove_managed_codex_hook_block(&content);
    if cleaned == content {
        return Ok(());
    }
    write_or_remove(config_path, &cleaned, config_path.parent().unwrap_or(config_path))
}

pub fn refuses_hook_tables(content: &str) -> bool {
    let is_toml = |text: &str| toml::from_str::<toml::Table>(text.trim_start_matches('\u{feff}')).is_ok();
    let tables: String = HOOK_EVENTS.iter().map(|event| format!("\n[[hooks.{event}]]")).collect();
    is_toml(content) && !is_toml(&format!("{content}{tables}"))
}

pub fn newline_of(content: &str) -> &'static str {
    if content.contains("\r\n") { "\r\n" } else { "\n" }
}

pub fn build_codex_hook_block(
    running_script_path: &Path,
    status_script_path: &Path,
    async_session_start: bool,
) -> String {
    let submit_command = any_shell_running_command(running_script_path, &["codex"]);
    let stop_command = any_shell_script_command(status_script_path, &["codex", "completed"]);
    let session_start_async = if async_session_start { "\nasync = true" } else { "" };
    let session_script_path = status_script_path.with_file_name(AGENT_SESSION_SCRIPT_FILE_NAME);
    let session_start_command = any_shell_script_command(&session_script_path, &["codex", "start"]);
    let session_end_command = any_shell_script_command(&session_script_path, &["codex", "end"]);
    let permission_command = any_shell_running_command(running_script_path, &["codex", AGENT_RUNNING_NOTIFICATION_ARG]);
    let approval_script_path = status_script_path.with_file_name(AGENT_APPROVAL_SCRIPT_FILE_NAME);
    let (submit_timeout, permission_timeout) = MARKER_HOOK_TIMEOUTS;
    let approval_command = any_shell_script_command(&approval_script_path, &["codex", "permission"]);

    format!(
        r#"{begin}

[[hooks.UserPromptSubmit]]
[[hooks.UserPromptSubmit.hooks]]
type = "command"
command = {submit_command}
command_windows = {submit_command}
timeout = {submit_timeout}
statusMessage = "Updating Fuyu agent status"

[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = {stop_command}
command_windows = {stop_command}
timeout = 5
statusMessage = "Updating Fuyu agent status"

[[hooks.SessionStart]]
[[hooks.SessionStart.hooks]]
type = "command"
command = {session_start_command}
command_windows = {session_start_command}
timeout = 15{session_start_async}

[[hooks.SessionEnd]]
[[hooks.SessionEnd.hooks]]
type = "command"
command = {session_end_command}
command_windows = {session_end_command}
timeout = 5

[[hooks.PermissionRequest]]
[[hooks.PermissionRequest.hooks]]
type = "command"
command = {permission_command}
command_windows = {permission_command}
timeout = {permission_timeout}

[[hooks.PermissionRequest.hooks]]
type = "command"
command = {approval_command}
command_windows = {approval_command}
timeout = {approval_timeout}

{end}"#,
        begin = ISLAND_HOOK_BLOCK_BEGIN,
        end = ISLAND_HOOK_BLOCK_END,
        submit_command = toml_basic_string(&submit_command),
        stop_command = toml_basic_string(&stop_command),
        session_start_command = toml_basic_string(&session_start_command),
        session_end_command = toml_basic_string(&session_end_command),
        permission_command = toml_basic_string(&permission_command),
        approval_command = toml_basic_string(&approval_command),
        approval_timeout = APPROVAL_HOOK_TIMEOUT_SECONDS,
    )
}

fn is_codex_hook_trust_header(line: &str) -> bool {
    let line = line.trim();
    line == "[hooks.state]" || line.starts_with("[hooks.state.")
}

fn ends_codex_hook_trust(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('[') || line == ISLAND_HOOK_BLOCK_END || begins_island_block(line)
}

pub fn without_codex_hook_trust(content: &str) -> String {
    let mut kept = String::with_capacity(content.len());
    let mut in_trust = false;
    for line in content.split_inclusive('\n') {
        if is_codex_hook_trust_header(line) {
            in_trust = true;
            continue;
        }
        if in_trust && !ends_codex_hook_trust(line) {
            continue;
        }
        in_trust = false;
        kept.push_str(line);
    }
    kept
}

pub fn codex_hook_trust_in_block(content: &str) -> Vec<String> {
    let block = content
        .lines()
        .skip_while(|line| line.trim() != ISLAND_HOOK_BLOCK_BEGIN)
        .skip(1)
        .take_while(|line| line.trim() != ISLAND_HOOK_BLOCK_END && !begins_island_block(line));
    let mut tables: Vec<Vec<&str>> = Vec::new();
    let mut in_trust = false;
    for line in block {
        if is_codex_hook_trust_header(line) {
            in_trust = true;
            tables.push(vec![line.trim_end()]);
        } else if in_trust && !ends_codex_hook_trust(line) {
            if let Some(table) = tables.last_mut() {
                table.push(line.trim_end());
            }
        } else {
            in_trust = false;
        }
    }
    tables
        .into_iter()
        .map(|table| table[..trailing_comments(&table)].join("\n").trim_end().to_string())
        .collect()
}

pub fn with_codex_hook_trust(block: String, trust: &[String]) -> String {
    match block.strip_suffix(ISLAND_HOOK_BLOCK_END) {
        Some(head) if !trust.is_empty() => format!("{head}{}\n\n{ISLAND_HOOK_BLOCK_END}", trust.join("\n\n")),
        _ => block,
    }
}

pub fn remove_managed_codex_hook_block(content: &str) -> String {
    let others = |block: &str| remove_legacy_codex_focusd_hooks(&tables_of_others(block, |header, _| is_codex_hook_trust_header(header)));
    let current = remove_hook_blocks(content, (ISLAND_HOOK_BLOCK_BEGIN, ISLAND_HOOK_BLOCK_END), BlockEnd::Marker, others);
    remove_legacy_codex_focusd_hooks(&remove_hook_blocks(&current, LEGACY_HOOK_BLOCK, BlockEnd::Marker, others))
}

pub fn begins_island_block(line: &str) -> bool {
    let line = line.trim();
    ["# BEGIN Fuyu ", "# BEGIN FocuSD "].iter().any(|begin| line.starts_with(begin))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEnd {
    Marker,
    Newline,
}

pub fn append_hook_block(content: &str, block: &str, newline: &str) -> String {
    let gap = if content.is_empty() { "" } else { newline };
    format!("{content}{gap}{}", block.replace("\r\n", "\n").replace('\n', newline))
}

fn after_newline(text: &str) -> Option<&str> {
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n'))
}

fn before_newline(text: &str) -> Option<&str> {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n'))
}

fn line_ending(text: &str) -> &str {
    &text[before_newline(text).map_or(text.len(), str::len)..]
}

fn at_line_start(text: &str) -> bool {
    text.is_empty() || text.ends_with('\n')
}

fn push_kept(next: &mut String, block: &str, kept: &str) {
    let kept = kept.trim_start_matches(['\r', '\n']);
    let newline = newline_of(block);
    let spaced = next.is_empty() || next.ends_with("\n\n") || next.ends_with("\n\r\n");
    if !spaced && block.lines().next().is_some_and(|line| line.trim().is_empty()) {
        next.push_str(newline);
    }
    next.push_str(kept.trim_end());
    next.push_str(newline);
}

fn without_gap(next: &mut String, tail: &str, rest: &str) -> bool {
    let remaining = format!("{tail}{rest}");
    let before = before_newline(next)
        .filter(|before| at_line_start(before) || remaining.is_empty() || after_newline(&remaining).is_some())
        .map(str::len);
    if let Some(length) = before {
        next.truncate(length);
    }
    if at_line_start(next) && after_newline(&remaining) == Some("") {
        return true;
    }
    next.push_str(tail);
    false
}

pub fn remove_hook_blocks(content: &str, (begin, end): (&str, &str), block_end: BlockEnd, others: impl Fn(&str) -> String) -> String {
    let mut next = String::new();
    let mut block: Option<String> = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        offset += line.len();
        let mark = line.trim();
        let Some(inside) = block.as_mut() else {
            if mark == begin {
                block = Some(String::new());
            } else if mark != end {
                next.push_str(line);
            }
            continue;
        };
        if mark != end && !begins_island_block(mark) {
            inside.push_str(line);
            continue;
        }
        let inside = std::mem::take(inside);
        let kept = others(&inside);
        block = (mark == begin).then(String::new);
        if !kept.trim().is_empty() {
            push_kept(&mut next, &inside, &kept);
        } else {
            let (tail, rest) = match (block_end, mark == end) {
                (BlockEnd::Newline, true) => ("", &content[offset..]),
                (BlockEnd::Newline, false) => ("", &content[offset - line.len()..]),
                (BlockEnd::Marker, true) => (line_ending(line), &content[offset..]),
                (BlockEnd::Marker, false) => (line_ending(&inside), &content[offset - line.len()..]),
            };
            if without_gap(&mut next, tail, rest) {
                return next;
            }
        }
        if mark != begin && mark != end {
            next.push_str(line);
        }
    }
    if let Some(rest) = block {
        let kept = others(&rest);
        if kept.trim().is_empty() {
            without_gap(&mut next, "", "");
        } else {
            push_kept(&mut next, &rest, &kept);
        }
    }
    next
}

fn trailing_comments(lines: &[&str]) -> usize {
    let is_loose = |line: &&str| line.trim().is_empty() || line.trim_start().starts_with('#');
    let loose = lines.len() - lines.iter().rev().take_while(|line| is_loose(line)).count();
    lines[loose..].iter().position(|line| line.trim_start().starts_with('#')).map_or(lines.len(), |at| loose + at)
}

pub fn tables_of_others(text: &str, is_ours: impl Fn(&str, &str) -> bool) -> String {
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let starts = (0..lines.len()).filter(|&at| lines[at].trim_start().starts_with('[')).collect::<Vec<_>>();
    let mut kept = lines[..starts.first().copied().unwrap_or(lines.len())].concat();
    for (at, &start) in starts.iter().enumerate() {
        let table = &lines[start..starts.get(at + 1).copied().unwrap_or(lines.len())];
        let ours = is_ours(table[0].trim(), &table.concat());
        kept.push_str(&table[if ours { trailing_comments(table) } else { 0 }..].concat());
    }
    kept
}

pub fn remove_legacy_codex_focusd_hooks(content: &str) -> String {
    let lines = content.split_inclusive('\n').collect::<Vec<_>>();
    let mut next_lines: Vec<&str> = Vec::new();
    let mut index = 0;
    let mut removed_any = false;

    while index < lines.len() {
        let trimmed = lines[index].trim();
        if let Some(hook_path) = codex_hook_event_path(trimmed) {
            let start = index;
            index += 1;

            while index < lines.len() && !lines[index].trim().starts_with('[') {
                index += 1;
            }

            let metadata_end = index;
            let mut kept_child_ranges = Vec::new();
            let mut removed_managed_child = false;
            let mut loose_comments: Vec<&str> = Vec::new();

            while index < lines.len() {
                let candidate = lines[index].trim();
                if !is_codex_nested_hook_header_for(candidate, &hook_path) {
                    break;
                }

                let child_start = index;
                index += 1;
                while index < lines.len() && !lines[index].trim().starts_with('[') {
                    index += 1;
                }

                if super::is_island_hook_text(&lines[child_start..index].concat()) {
                    removed_managed_child = true;
                    let child = &lines[child_start..index];
                    loose_comments.extend_from_slice(&child[trailing_comments(child)..]);
                } else {
                    kept_child_ranges.push(child_start..index);
                }
            }

            if !removed_managed_child {
                next_lines.extend_from_slice(&lines[start..index]);
                continue;
            }

            removed_any = true;
            if !kept_child_ranges.is_empty() {
                next_lines.extend_from_slice(&lines[start..metadata_end]);
            }
            for range in kept_child_ranges {
                next_lines.extend_from_slice(&lines[range]);
            }
            next_lines.extend(loose_comments);
            continue;
        }

        next_lines.push(lines[index]);
        index += 1;
    }

    if !removed_any {
        return content.to_string();
    }
    next_lines.concat()
}


pub fn codex_hook_event_path(header: &str) -> Option<String> {
    if !header.starts_with("[[hooks.") || !header.ends_with("]]") {
        return None;
    }

    let hook_path = header.strip_prefix("[[")?.strip_suffix("]]")?;
    if hook_path.ends_with(".hooks") {
        return None;
    }

    Some(hook_path.to_string())
}

pub fn is_codex_nested_hook_header_for(header: &str, hook_path: &str) -> bool {
    header == format!("[[{hook_path}.hooks]]")
}

pub fn cmd_would_expand(path: &str) -> bool {
    path.matches('%').count() > 1
}

#[cfg(windows)]
fn guarded_cmd(cmd: &str, script_path: &Path, runner: &str, args: &str) -> String {
    let script = script_path.to_string_lossy();
    if !cmd_would_expand(&script) {
        return format!("{cmd} /d /s /c \"if exist \"{script}\" ({runner}\"{script}\" {args}) else exit /b 0\"");
    }
    let script = script.replace('^', "^^").replace('!', "^!").replace('%', "!FUYU_PERCENT!");
    format!("{cmd} /d /v:on /s /c \"set \"FUYU_PERCENT=%\" & if exist \"{script}\" ({runner}\"{script}\" {args}) else exit /b 0\"")
}

#[cfg(windows)]
pub fn agent_running_command(script_path: &Path, provider: &str) -> String {
    guarded_cmd(&SystemPrograms::installed().cmd, script_path, "", provider)
}

#[cfg(windows)]
pub fn agent_running_command_with(script_path: &Path, provider: &str, arg: &str) -> String {
    guarded_cmd(&SystemPrograms::installed().cmd, script_path, "", &format!("{provider} {arg}"))
}

#[cfg(windows)]
pub fn agent_status_command(script_path: &Path, provider: &str, phase: &str) -> String {
    let programs = SystemPrograms::installed();
    let runner = format!("{} -NoProfile -ExecutionPolicy Bypass -File ", programs.powershell);
    guarded_cmd(&programs.cmd, script_path, &runner, &format!("{provider} {phase}"))
}

#[cfg(windows)]
pub fn any_shell_running_command(script_path: &Path, args: &[&str]) -> String {
    super::claude_hooks::running_command_with(&SystemPrograms::installed().with_forward_slashes(), script_path, args)
}

#[cfg(windows)]
pub fn any_shell_script_command(script_path: &Path, args: &[&str]) -> String {
    super::claude_hooks::script_command_with(&SystemPrograms::installed().with_forward_slashes(), script_path, args)
}

#[cfg(not(windows))]
fn shell_quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(not(windows))]
pub fn any_shell_running_command(script_path: &Path, args: &[&str]) -> String {
    let script = shell_quoted(script_path);
    format!("[ -f {script} ] && exec /bin/sh {script} {} || exit 0", args.join(" "))
}

#[cfg(not(windows))]
pub fn any_shell_script_command(script_path: &Path, args: &[&str]) -> String {
    any_shell_running_command(script_path, args)
}

#[cfg(not(windows))]
pub fn agent_running_command(script_path: &Path, provider: &str) -> String {
    let script = shell_quoted(script_path);
    format!("[ -f {script} ] && exec /bin/sh {script} {provider} || exit 0")
}

#[cfg(not(windows))]
pub fn agent_running_command_with(script_path: &Path, provider: &str, arg: &str) -> String {
    let script = shell_quoted(script_path);
    format!("[ -f {script} ] && exec /bin/sh {script} {provider} {arg} || exit 0")
}

#[cfg(not(windows))]
pub fn agent_status_command(script_path: &Path, provider: &str, phase: &str) -> String {
    let script = shell_quoted(script_path);
    format!("[ -f {script} ] && exec /bin/sh {script} {provider} {phase} || exit 0")
}

pub fn toml_basic_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn prompt_submit_hook_only_marks_running() {
        let block = build_codex_hook_block(
            Path::new(r"C:\a b\fuyu-agent-running.cmd"),
            Path::new(r"C:\a b\fuyu-agent-status.ps1"),
            false,
        );
        assert!(!block.contains("async"));
        let background = build_codex_hook_block(Path::new(r"C:\r.cmd"), Path::new(r"C:\s.ps1"), true);
        assert!(background.contains("timeout = 15\nasync = true\n"));
        assert_eq!(background.matches("async = true").count(), 1, "only SessionStart runs in the background");

        let powershell = SystemPrograms::installed().with_forward_slashes().powershell;
        let call = |script: &str, args: &str| {
            toml_basic_string(&format!(
                "{powershell} -NoProfile -ExecutionPolicy Bypass -Command \"if (Test-Path -LiteralPath 'C:/a b/{script}') {{ & 'C:/a b/{script}' {args} }}\""
            ))
        };
        for (script, args, timeout) in [
            ("fuyu-agent-running.cmd", "codex", 5),
            ("fuyu-agent-status.ps1", "codex completed", 5),
            ("fuyu-agent-session.ps1", "codex start", 15),
            ("fuyu-agent-session.ps1", "codex end", 5),
            ("fuyu-agent-running.cmd", "codex notification", 5),
            ("fuyu-agent-approval.ps1", "codex permission", APPROVAL_HOOK_TIMEOUT_SECONDS),
        ] {
            let command = call(script, args);
            assert!(block.contains(&format!("command = {command}\ncommand_windows = {command}\ntimeout = {timeout}\n")), "{script} {args}: {block}");
        }
        assert!(!block.contains("capture") && !block.contains("cmd.exe"));
        assert!(block.contains("[[hooks.SessionStart]]") && block.contains("[[hooks.PermissionRequest]]"));
        assert_eq!(
            agent_running_command(Path::new(r"C:\s.cmd"), "codex"),
            format!(r#"{} /d /s /c "if exist "C:\s.cmd" ("C:\s.cmd" codex) else exit /b 0""#, SystemPrograms::installed().cmd)
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn mac_commands_quote_the_script_for_the_shell() {
        let block = build_codex_hook_block(Path::new("/Users/a b/.fuyu/fuyu-agent-running.sh"), Path::new("/Users/a b/.fuyu/fuyu-agent-status.sh"), false);
        assert!(block.contains(r#"command = "[ -f '/Users/a b/.fuyu/fuyu-agent-running.sh' ] && exec /bin/sh '/Users/a b/.fuyu/fuyu-agent-running.sh' codex || exit 0""#));
        assert!(block.contains(r#"command = "[ -f '/Users/a b/.fuyu/fuyu-agent-session.sh' ] && exec /bin/sh '/Users/a b/.fuyu/fuyu-agent-session.sh' codex start || exit 0""#));
        assert!(block.contains(r#"command = "[ -f '/Users/a b/.fuyu/fuyu-agent-approval.sh' ] && exec /bin/sh '/Users/a b/.fuyu/fuyu-agent-approval.sh' codex permission || exit 0""#));
        assert!(block.contains("codex || exit 0\"\ntimeout = 1\n") && block.contains("codex notification || exit 0\"\ntimeout = 2\n"));
        assert_eq!(
            agent_running_command(Path::new("/tmp/it's.sh"), "codex"),
            r#"[ -f '/tmp/it'\''s.sh' ] && exec /bin/sh '/tmp/it'\''s.sh' codex || exit 0"#
        );
    }

}
