use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::mime::cut_utf8;
use crate::services::Pacer;

pub const MAX_BODY_BYTES: u64 = 512 * 1024;
pub const MAX_INLINE_IMAGES: usize = 8;
pub const MAX_INLINE_IMAGE_BYTES: u64 = 512 * 1024;
pub const MAX_INLINE_TOTAL_BYTES: u64 = 1_536 * 1024;
pub const MAX_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024;
pub const MAX_DISPLAY_MARKDOWN_CHARS: usize = 64 * 1024;
pub const MAX_EXTRACTED_LINKS: usize = 16;
pub const MAX_EXTRACTED_TABLES: usize = 4;

pub const ALLOWED_TAGS: [&str; 30] = [
    "p", "br", "div", "span", "h1", "h2", "h3", "h4", "strong", "b", "em", "i", "u", "s",
    "blockquote", "pre", "code", "ul", "ol", "li", "table", "thead", "tbody", "tfoot", "tr", "th",
    "td", "a", "hr", "img",
];

pub const ALLOWED_ATTRS: [&str; 8] = [
    "href", "title", "colspan", "rowspan", "src", "alt", "width", "height",
];

const DROP_CONTENT_TAGS: [&str; 7] = [
    "script", "style", "head", "noscript", "iframe", "object", "svg",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedBody {
    pub sanitized_html: String,
    pub markdown: String,
    pub plain_text: String,
    pub links: Vec<MailLink>,
    pub tables: Vec<DataTable>,
    pub remote_image_count: usize,
    pub inline_image_count: usize,
}

pub fn normalize_cid(raw: &str) -> String {
    raw.trim().trim_start_matches('<').trim_end_matches('>').trim().to_owned()
}

fn strip_cid_prefix(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.len() > 4 && trimmed[..4].eq_ignore_ascii_case("cid:") {
        Some(trimmed[4..].trim())
    } else {
        None
    }
}

pub fn cid_references(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for attrs in scan_tag_attrs(html, "img") {
        for (name, val) in attrs {
            if name == "src"
                && let Some(cid) = strip_cid_prefix(&val)
            {
                let norm = normalize_cid(cid);
                if !norm.is_empty() && seen.insert(norm.clone()) {
                    found.push(norm);
                    if found.len() >= MAX_INLINE_IMAGES {
                        return found;
                    }
                }
            }
        }
    }
    found
}

pub fn replace_cid_references(html: &str, replacements: &BTreeMap<String, String>) -> (String, usize) {
    if replacements.is_empty() {
        return (html.to_owned(), 0);
    }
    let mut out = String::with_capacity(html.len());
    let mut replaced = 0usize;
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 4 <= bytes.len() && html[i..i + 4].eq_ignore_ascii_case("cid:") {
            let start_id = i + 4;
            let mut end_id = start_id;
            while end_id < bytes.len() {
                let b = bytes[end_id];
                if matches!(b, b'"' | b'\'' | b' ' | b'\t' | b'\r' | b'\n' | b'>' | b')') {
                    break;
                }
                end_id += 1;
            }
            let token = normalize_cid(&html[start_id..end_id]);
            if let Some(target) = replacements.get(&token) {
                out.push_str(target);
                replaced += 1;
                i = end_id;
                continue;
            }
        }
        let ch = html[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    (out, replaced)
}

fn is_remote_http(url: &str) -> bool {
    let trimmed = url.trim();
    (trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("http://"))
        || (trimmed.len() > 8 && trimmed[..8].eq_ignore_ascii_case("https://"))
}

fn is_safe_image_src(url: &str, allow_remote: bool) -> bool {
    let trimmed = url.trim();
    if trimmed.len() > 11 && trimmed[..11].eq_ignore_ascii_case("data:image/") {
        return !trimmed.bytes().any(|b| b < 0x20);
    }
    if trimmed.starts_with("blob:") && trimmed[5..].bytes().all(|b| b.is_ascii_digit()) && trimmed.len() > 5 {
        return true;
    }
    allow_remote && is_remote_http(trimmed)
}

fn is_safe_href(url: &str) -> bool {
    is_remote_http(url) && !url.trim().bytes().any(|b| b < 0x20)
}

pub fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';').filter(|&s| s <= 12) {
            let ent = &after[..semi];
            let decoded = match ent {
                "lt" | "LT" => Some('<'),
                "gt" | "GT" => Some('>'),
                "amp" | "AMP" => Some('&'),
                "quot" | "QUOT" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" | "NBSP" => Some(' '),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn escape_attr(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ if !ch.is_control() => out.push(ch),
            _ => {}
        }
    }
    out
}

type TagAttrs = Vec<(String, String)>;
type ParsedTag = (bool, String, TagAttrs, bool);

fn parse_tag(inside: &str) -> Option<ParsedTag> {
    let trimmed = inside.trim();
    if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('?') {
        return None;
    }
    let (closing, body) = match trimmed.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    let self_closing = body.ends_with('/');
    let body = body.trim_end_matches('/').trim();
    let name_len = body
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if name_len == 0 {
        return None;
    }
    let tag = body[..name_len].to_ascii_lowercase();
    if closing {
        return Some((true, tag, Vec::new(), false));
    }
    let mut attrs = Vec::new();
    let mut cur = body[name_len..].trim_start();
    while !cur.is_empty() {
        let key_len = cur
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b':'))
            .count();
        if key_len == 0 {
            let next = cur.chars().next().map_or(1, char::len_utf8);
            cur = cur[next..].trim_start();
            continue;
        }
        let key = cur[..key_len].to_ascii_lowercase();
        cur = cur[key_len..].trim_start();
        let val = if let Some(after_eq) = cur.strip_prefix('=') {
            cur = after_eq.trim_start();
            if let Some(quote) = cur.chars().next().filter(|&q| q == '"' || q == '\'') {
                let rest_q = &cur[1..];
                match rest_q.find(quote) {
                    Some(end) => {
                        let v = decode_entities(&rest_q[..end]);
                        cur = rest_q[end + 1..].trim_start();
                        v
                    }
                    None => {
                        let v = decode_entities(rest_q);
                        cur = "";
                        v
                    }
                }
            } else {
                let vlen = cur.bytes().take_while(|b| !b.is_ascii_whitespace()).count();
                let v = decode_entities(&cur[..vlen]);
                cur = cur[vlen..].trim_start();
                v
            }
        } else {
            String::new()
        };
        attrs.push((key, val));
    }
    Some((false, tag, attrs, self_closing))
}

fn scan_tag_attrs(html: &str, wanted_tag: &str) -> Vec<Vec<(String, String)>> {
    let mut result = Vec::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        let after = &rest[lt + 1..];
        let Some(gt) = after.find('>') else {
            break;
        };
        if let Some((false, tag, attrs, _)) = parse_tag(&after[..gt])
            && tag == wanted_tag
        {
            result.push(attrs);
        }
        rest = &after[gt + 1..];
    }
    result
}

#[derive(Default)]
struct TableAcc {
    rows: Vec<Vec<(bool, String)>>,
    in_row: bool,
    current_row: Vec<(bool, String)>,
    current_cell: Option<(bool, String)>,
}

impl TableAcc {
    fn classify(self) -> Option<DataTable> {
        let is_data = self.rows.len() >= 2
            && self.rows[0].len() >= 2
            && self.rows.iter().all(|row| row.len() >= 2)
            && self.rows[0].iter().all(|(is_th, _)| *is_th);
        if !is_data {
            return None;
        }
        let cols = self.rows[0].len();
        let headers: Vec<String> = self.rows[0]
            .iter()
            .enumerate()
            .map(|(idx, (_, text))| {
                let trimmed = collapse_inline_ws(text);
                if trimmed.is_empty() {
                    format!("#{}", idx + 1)
                } else {
                    trimmed
                }
            })
            .collect();
        let rows = self.rows[1..]
            .iter()
            .map(|row| {
                (0..cols)
                    .map(|idx| row.get(idx).map_or_else(String::new, |(_, t)| collapse_inline_ws(t)))
                    .collect()
            })
            .collect();
        Some(DataTable { headers, rows })
    }
}

fn collapse_inline_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push_plain(target: &mut String, piece: &str) {
    for ch in piece.chars() {
        if ch.is_whitespace() {
            if !target.is_empty() && !target.ends_with([' ', '\n']) {
                target.push(' ');
            }
        } else if !ch.is_control() {
            target.push(ch);
        }
    }
}

fn ensure_newline(target: &mut String) {
    if !target.is_empty() && !target.ends_with('\n') {
        target.push('\n');
    }
}

pub async fn sanitize_html(
    raw_html: &str,
    allow_remote_images: bool,
    cid_map: &BTreeMap<String, String>,
    pacer: &mut Pacer,
) -> SanitizedBody {
    let (with_cids, inline_image_count) = replace_cid_references(raw_html, cid_map);
    pacer.spend(with_cids.len() / 2 + 1).await;

    let mut sanitized_html = String::with_capacity(with_cids.len().min(65_536));
    let mut markdown = String::with_capacity(with_cids.len().min(32_768));
    let mut plain_text = String::with_capacity(with_cids.len().min(32_768));
    let mut links: Vec<MailLink> = Vec::new();
    let mut seen_links = BTreeSet::new();
    let mut tables: Vec<DataTable> = Vec::new();
    let mut remote_image_count = 0usize;

    let mut drop_depth: Option<(String, usize)> = None;
    let mut active_link: Option<(String, String)> = None;
    let mut table_acc: Option<TableAcc> = None;
    let mut table_html_starts: Vec<usize> = Vec::new();

    let mut cursor = 0usize;
    let bytes = with_cids.as_bytes();
    while cursor < bytes.len() {
        let next_lt = with_cids[cursor..].find('<').map(|off| cursor + off);
        let text_end = next_lt.unwrap_or(bytes.len());
        if text_end > cursor {
            let chunk = &with_cids[cursor..text_end];
            pacer.spend(chunk.len()).await;
            if drop_depth.is_none() {
                let decoded = decode_entities(chunk);
                sanitized_html.push_str(&escape_attr(&decoded));
                push_plain(&mut plain_text, &decoded);
                push_plain(&mut markdown, &decoded);
                if let Some((_, label)) = &mut active_link {
                    push_plain(label, &decoded);
                }
                if let Some(acc) = &mut table_acc
                    && let Some((_, cell_text)) = &mut acc.current_cell
                {
                    push_plain(cell_text, &decoded);
                }
            }
            cursor = text_end;
        }
        if cursor >= bytes.len() {
            break;
        }
        if with_cids[cursor..].starts_with("<!--") {
            if let Some(end_c) = with_cids[cursor + 4..].find("-->") {
                pacer.spend(end_c + 7).await;
                cursor += 4 + end_c + 3;
                continue;
            }
            break;
        }
        let Some(gt_rel) = with_cids[cursor + 1..].find('>') else {
            break;
        };
        let inside = &with_cids[cursor + 1..cursor + 1 + gt_rel];
        pacer.spend(gt_rel + 2).await;
        cursor += gt_rel + 2;

        let Some((closing, tag, attrs, self_closing)) = parse_tag(inside) else {
            continue;
        };

        if let Some((ref dropped_tag, ref mut depth)) = drop_depth {
            if tag == *dropped_tag {
                if closing {
                    *depth = depth.saturating_sub(1);
                    if *depth == 0 {
                        drop_depth = None;
                    }
                } else if !self_closing {
                    *depth += 1;
                }
            }
            continue;
        }

        if !closing && DROP_CONTENT_TAGS.contains(&tag.as_str()) {
            if !self_closing {
                drop_depth = Some((tag, 1));
            }
            continue;
        }

        if !ALLOWED_TAGS.contains(&tag.as_str()) {
            continue;
        }

        let is_void = matches!(tag.as_str(), "br" | "hr" | "img");
        if closing {
            if is_void {
                continue;
            }
            match tag.as_str() {
                "p" | "div" | "blockquote" | "pre" | "li" | "h1" | "h2" | "h3" | "h4" | "tr" => {
                    ensure_newline(&mut plain_text);
                    ensure_newline(&mut markdown);
                }
                _ => {}
            }
            if tag == "a"
                && let Some((url, label)) = active_link.take()
                && links.len() < MAX_EXTRACTED_LINKS
                && seen_links.insert(url.clone())
            {
                let clean_label = if label.trim().is_empty() { url.clone() } else { label.trim().to_owned() };
                links.push(MailLink { label: clean_label, url });
            }
            if let Some(acc) = &mut table_acc {
                match tag.as_str() {
                    "th" | "td" => {
                        if let Some(cell) = acc.current_cell.take() {
                            acc.current_row.push(cell);
                        }
                        plain_text.push(' ');
                        markdown.push(' ');
                    }
                    "tr" => {
                        if acc.in_row && !acc.current_row.is_empty() {
                            acc.rows.push(std::mem::take(&mut acc.current_row));
                        }
                        acc.in_row = false;
                    }
                    _ => {}
                }
            }
            if tag == "table" {
                let start_pos = table_html_starts.pop();
                if table_html_starts.is_empty()
                    && let Some(acc) = table_acc.take()
                    && let Some(dt) = acc.classify()
                {
                    if let Some(pos) = start_pos
                        && sanitized_html.get(pos..pos + 6) == Some("<table")
                    {
                        sanitized_html.insert_str(pos + 6, " data-mail-table=\"data\"");
                    }
                    if tables.len() < MAX_EXTRACTED_TABLES {
                        tables.push(dt);
                    }
                }
            }
            sanitized_html.push_str("</");
            sanitized_html.push_str(&tag);
            sanitized_html.push('>');
            continue;
        }

        if tag == "img" {
            let mut src_val = None;
            let mut alt_val = String::new();
            let mut kept_attrs = Vec::new();
            for (k, v) in attrs {
                if !ALLOWED_ATTRS.contains(&k.as_str()) || k.starts_with("on") {
                    continue;
                }
                if k == "src" {
                    if is_remote_http(&v) {
                        remote_image_count += 1;
                    }
                    if is_safe_image_src(&v, allow_remote_images) {
                        src_val = Some(v);
                    }
                } else if k == "alt" {
                    alt_val = v.clone();
                    kept_attrs.push((k, v));
                } else if k != "href" {
                    kept_attrs.push((k, v));
                }
            }
            if let Some(src) = src_val {
                sanitized_html.push_str("<img src=\"");
                sanitized_html.push_str(&escape_attr(&src));
                sanitized_html.push('"');
                for (k, v) in kept_attrs {
                    sanitized_html.push(' ');
                    sanitized_html.push_str(&k);
                    sanitized_html.push_str("=\"");
                    sanitized_html.push_str(&escape_attr(&v));
                    sanitized_html.push('"');
                }
                sanitized_html.push('>');
                if !alt_val.trim().is_empty() {
                    push_plain(&mut plain_text, &alt_val);
                    push_plain(&mut markdown, &alt_val);
                }
            }
            continue;
        }

        match tag.as_str() {
            "br" => {
                ensure_newline(&mut plain_text);
                ensure_newline(&mut markdown);
            }
            "hr" => {
                ensure_newline(&mut plain_text);
                ensure_newline(&mut markdown);
                markdown.push_str("---\n");
            }
            "p" | "div" | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4" => {
                ensure_newline(&mut plain_text);
                ensure_newline(&mut markdown);
            }
            "li" => {
                ensure_newline(&mut plain_text);
                ensure_newline(&mut markdown);
                markdown.push_str("- ");
            }
            "table" => {
                table_html_starts.push(sanitized_html.len());
                if table_acc.is_none() {
                    table_acc = Some(TableAcc::default());
                }
            }
            "tr" => {
                if let Some(acc) = &mut table_acc {
                    acc.in_row = true;
                    acc.current_row.clear();
                }
            }
            "th" | "td" => {
                if let Some(acc) = &mut table_acc {
                    acc.current_cell = Some((tag == "th", String::new()));
                }
            }
            _ => {}
        }

        sanitized_html.push('<');
        sanitized_html.push_str(&tag);
        for (k, v) in attrs {
            if !ALLOWED_ATTRS.contains(&k.as_str()) || k.starts_with("on") {
                continue;
            }
            if k == "href" {
                if tag == "a" && is_safe_href(&v) {
                    let clean_url = v.trim().to_owned();
                    active_link = Some((clean_url.clone(), String::new()));
                    sanitized_html.push_str(" href=\"");
                    sanitized_html.push_str(&escape_attr(&clean_url));
                    sanitized_html.push('"');
                }
                continue;
            }
            if k == "src" {
                continue;
            }
            sanitized_html.push(' ');
            sanitized_html.push_str(&k);
            sanitized_html.push_str("=\"");
            sanitized_html.push_str(&escape_attr(&v));
            sanitized_html.push('"');
        }
        sanitized_html.push('>');
    }

    for token in plain_text.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| ".,;:!?()[]<>\"'".contains(c));
        if is_safe_href(trimmed)
            && links.len() < MAX_EXTRACTED_LINKS
            && seen_links.insert(trimmed.to_owned())
        {
            links.push(MailLink {
                label: trimmed.to_owned(),
                url: trimmed.to_owned(),
            });
        }
    }

    SanitizedBody {
        sanitized_html,
        markdown: cut_utf8(markdown.trim(), MAX_DISPLAY_MARKDOWN_CHARS),
        plain_text: plain_text.trim().to_owned(),
        links,
        tables,
        remote_image_count,
        inline_image_count,
    }
}

pub fn render_plain_body(raw_text: &str) -> SanitizedBody {
    let mut links = Vec::new();
    let mut seen = BTreeSet::new();
    for token in raw_text.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| ".,;:!?()[]<>\"'".contains(c));
        if is_safe_href(trimmed) && links.len() < MAX_EXTRACTED_LINKS && seen.insert(trimmed.to_owned()) {
            links.push(MailLink {
                label: trimmed.to_owned(),
                url: trimmed.to_owned(),
            });
        }
    }
    let clean: String = raw_text
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    let trimmed = clean.trim();
    SanitizedBody {
        sanitized_html: String::new(),
        markdown: cut_utf8(trimmed, MAX_DISPLAY_MARKDOWN_CHARS),
        plain_text: trimmed.to_owned(),
        links,
        tables: Vec::new(),
        remote_image_count: 0,
        inline_image_count: 0,
    }
}
