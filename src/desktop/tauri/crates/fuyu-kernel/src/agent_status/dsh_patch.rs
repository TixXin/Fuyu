use super::dsh_hooks::{LEGACY_BRIDGE_PACKAGE, LEGACY_HOOKS_FILE_NAME, PLUGIN_ID, PLUGIN_PACKAGE_NAME};

fn indent_of(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b' ').count()
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

fn item_text(line: &str) -> Option<&str> {
    let text = line.trim();
    if text == "-" { Some("") } else { text.strip_prefix("- ").map(str::trim_start) }
}

fn item_end(lines: &[&str], start: usize) -> usize {
    let indent = indent_of(lines[start]);
    let mut end = start + 1;
    for (at, line) in lines.iter().enumerate().skip(start + 1) {
        if is_blank(line) || (is_comment(line) && indent_of(line) <= indent) {
            continue;
        }
        if indent_of(line) <= indent {
            break;
        }
        end = at + 1;
    }
    end
}

fn own_lines<'a>(item: &[&'a str]) -> Vec<&'a str> {
    let first = item_text(item[0]).unwrap_or_default();
    let rest = || item[1..].iter().filter(|line| !is_blank(line) && !is_comment(line));
    let key_indent = match first {
        "" => rest().next().map_or(0, |line| indent_of(line)),
        _ => item[0].trim_end().len() - first.len(),
    };
    let keys = rest().filter(|line| indent_of(line) == key_indent && item_text(line).is_none()).map(|line| line.trim());
    std::iter::once(first).filter(|first| !first.is_empty()).chain(keys).collect()
}

fn value_of<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let value = line.strip_prefix(key)?.strip_prefix(':')?;
    let value = value.split(" #").next().unwrap_or(value).trim();
    Some(value.trim_matches(['"', '\'']))
}

fn loads_fuyu(text: &str) -> bool {
    text.contains(PLUGIN_PACKAGE_NAME) || text.contains(LEGACY_BRIDGE_PACKAGE) || text.contains(LEGACY_HOOKS_FILE_NAME)
}

fn is_ours(item: &[&str]) -> bool {
    let own = own_lines(item);
    let Some(first) = own.first() else {
        return false;
    };
    if first.starts_with('{') {
        return !first.contains('[') && (loads_fuyu(first) || (first.contains("id:") && first.contains(PLUGIN_ID)));
    }
    if own.iter().any(|line| value_of(line, "id") == Some(PLUGIN_ID) || value_of(line, "name").is_some_and(loads_fuyu)) {
        return true;
    }
    let has_items = item[1..].iter().any(|line| item_text(line).is_some());
    let is_scalar = item.len() == 1 && !first.contains(": ") && !first.ends_with(':');
    (is_scalar && loads_fuyu(first)) || (!has_items && !first.starts_with("insert:") && item.iter().any(|line| line.contains(LEGACY_HOOKS_FILE_NAME)))
}

fn only_inserted_ours(item: &[&str], left: &[&str]) -> bool {
    let own = own_lines(item);
    let inserts = own.iter().any(|line| value_of(line, "insert") == Some(""));
    inserts
        && own.iter().all(|line| line.starts_with("insert:") || line.starts_with("id:"))
        && left.iter().all(|line| is_blank(line) || own.contains(&line.trim()))
}

fn kept<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut left = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        if item_text(lines[at]).is_none() {
            left.push(lines[at]);
            at += 1;
            continue;
        }
        let end = item_end(lines, at);
        let item = &lines[at..end];
        at = end;
        if is_ours(item) {
            continue;
        }
        let inside = kept(&item[1..]);
        if inside.len() + 1 < item.len() && only_inserted_ours(item, &inside) {
            continue;
        }
        left.push(item[0]);
        left.extend(inside);
    }
    left
}

pub fn without_fuyu(text: &str) -> String {
    kept(&text.split_inclusive('\n').collect::<Vec<_>>()).concat()
}

pub fn without_comments(text: &str) -> String {
    text.split_inclusive('\n').filter(|line| !is_comment(line)).collect()
}
