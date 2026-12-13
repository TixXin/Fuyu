const SKIP_HTML_TAGS: &[&str] = &["script", "style", "head", "svg", "noscript"];

const BLOCK_CLOSE_TAGS: &[&str] = &[
    "p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "table",
    "section", "article", "header", "footer",
];

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = bytes[i + 1..].iter().take(16).position(|&b| b == b';') {
                let entity = &text[i + 1..i + 1 + semi_rel];
                let decoded = match entity.to_ascii_lowercase().as_str() {
                    "nbsp" => Some(' '),
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    other if other.starts_with("#x") => u32::from_str_radix(&other[2..], 16)
                        .ok()
                        .filter(|&code| code > 0)
                        .and_then(char::from_u32),
                    other if other.starts_with('#') => other[1..]
                        .parse::<u32>()
                        .ok()
                        .filter(|&code| code > 0)
                        .and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i += semi_rel + 2;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub(crate) fn html_to_plain_text(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let mut raw = String::with_capacity(html.len());
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(gt_rel) = bytes[i + 1..].iter().position(|&b| b == b'>') {
                let tag_end = i + 1 + gt_rel + 1;
                let inner = html[i + 1..i + 1 + gt_rel].trim();
                let is_close = inner.starts_with('/');
                let name_slice = inner.trim_start_matches('/').trim_start();
                let name_len = name_slice
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric())
                    .count();
                let tag_name = name_slice[..name_len].to_ascii_lowercase();
                if !is_close && SKIP_HTML_TAGS.contains(&tag_name.as_str()) {
                    let close_needle = format!("</{tag_name}");
                    let rest_lower = html[tag_end..].to_ascii_lowercase();
                    if let Some(close_pos) = rest_lower.find(&close_needle) {
                        let after_name = tag_end + close_pos + close_needle.len();
                        let skip_end = html[after_name..]
                            .find('>')
                            .map_or(html.len(), |p| after_name + p + 1);
                        raw.push(' ');
                        i = skip_end;
                        continue;
                    }
                }
                if !is_close && (tag_name == "br" || tag_name == "hr") {
                    raw.push('\n');
                } else if is_close && BLOCK_CLOSE_TAGS.contains(&tag_name.as_str()) {
                    raw.push('\n');
                } else if is_close && (tag_name == "td" || tag_name == "th") {
                    raw.push('\t');
                }
                i = tag_end;
                continue;
            }
        }
        let ch = html[i..].chars().next().unwrap_or('\0');
        raw.push(ch);
        i += ch.len_utf8();
    }
    let decoded = decode_entities(&raw).replace("\r\n", "\n").replace('\r', "\n");
    let mut collapsed = String::with_capacity(decoded.len());
    let mut in_space = false;
    for ch in decoded.chars() {
        if matches!(ch, ' ' | '\x0c' | '\x0b') {
            if !in_space {
                collapsed.push(' ');
                in_space = true;
            }
        } else {
            in_space = false;
            collapsed.push(ch);
        }
    }
    let lines: Vec<&str> = collapsed
        .split('\n')
        .map(|line| line.trim_matches([' ', '\t']))
        .collect();
    let mut out = String::with_capacity(collapsed.len());
    let mut blank_run = 0usize;
    for line in lines {
        if line.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            blank_run = 0;
            out.push_str(line);
        }
    }
    out.trim().to_owned()
}
