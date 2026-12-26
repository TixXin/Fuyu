use fuyu_plugin::view::{Node, Span, Text, markdown};

fn pair(text: &str, open: &str, close: &str) -> Option<(usize, usize, usize)> {
    let start = text.find(open)?;
    let inside = start + open.len();
    let long = text[inside..].find(close)?;
    Some((start, inside + long, inside + long + close.len()))
}

fn has_bold(line: &str) -> bool {
    pair(line, "**", "**")
        .is_some_and(|(start, end, _)| !line[start + 2..end].contains('*') && end > start + 2)
}

fn link_at(text: &str) -> Option<(usize, usize, &str)> {
    let mut from = 0;
    while let Some(middle) = text[from..].find("](").map(|at| from + at) {
        let start = text[..middle].rfind('[').filter(|start| middle > start + 1);
        let end = text[middle + 2..].find(')').map(|long| middle + 2 + long);
        if let (Some(start), Some(end)) = (start, end) {
            let url = &text[middle + 2..end];
            let web = url.starts_with("https://") || url.starts_with("http://");
            if web && !url.contains(char::is_whitespace) {
                return Some((start, end + 1, &text[start + 1..middle]));
            }
        }
        from = middle + 2;
    }
    None
}

fn is_heading(line: &str) -> bool {
    let marks = line.chars().take_while(|letter| *letter == '#').count();
    (1..=6).contains(&marks) && line[marks..].starts_with(' ') && !line[marks..].trim().is_empty()
}

fn item_text(line: &str) -> Option<&str> {
    let dash = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark));
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let number = || {
        line[digits..]
            .strip_prefix(['.', ')'])?
            .strip_prefix(' ')
            .filter(|_| digits > 0)
    };
    dash.or_else(number)
        .map(str::trim)
        .filter(|rest| !rest.is_empty())
}

fn is_ruler(line: &str) -> bool {
    line.contains('-') && line.chars().all(|letter| " |:-".contains(letter))
}

fn cells(line: &str) -> usize {
    line.trim().trim_matches('|').split('|').count()
}

fn has_table(lines: &[&str]) -> bool {
    lines.windows(2).any(|pair| {
        pair[0].contains('|') && is_ruler(pair[1].trim()) && cells(pair[0]) == cells(pair[1])
    })
}

pub fn is_markdown(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let fenced = lines
        .iter()
        .any(|line| line.trim_start().starts_with("```"));
    if fenced
        || has_table(&lines)
        || lines
            .iter()
            .any(|line| has_bold(line) || link_at(line).is_some())
    {
        return true;
    }
    let filled: Vec<&str> = lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    filled.len() >= 3
        && filled
            .iter()
            .filter(|line| is_heading(line) || item_text(line).is_some())
            .count()
            >= 2
}

fn plain(line: &str) -> String {
    let mut line = line.trim();
    if is_heading(line) {
        line = line.trim_start_matches('#').trim();
    }
    line = line.strip_prefix('>').map_or(line, str::trim);
    line = item_text(line).unwrap_or(line);
    if line.starts_with("```") {
        return String::new();
    }
    let mut line = line
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" · ")
        .replace("**", "")
        .replace('`', "");
    while let Some((start, end, label)) =
        link_at(&line).map(|(start, end, label)| (start, end, label.to_owned()))
    {
        line.replace_range(start..end, &label);
    }
    line
}

pub fn one_line(text: &str) -> String {
    if !is_markdown(text) {
        return text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let lines = text
        .lines()
        .filter(|line| !is_ruler(line.trim()))
        .map(plain)
        .filter(|line| !line.is_empty());
    lines
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn web_end(text: &str) -> usize {
    let is_part = |letter: char| letter.is_ascii_graphic() && !"<>\"`{}|\\^".contains(letter);
    let end = text.find(|letter| !is_part(letter)).unwrap_or(text.len());
    text[..end]
        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '\''])
        .len()
}

fn spans(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = [rest.find("https://"), rest.find("http://")]
        .into_iter()
        .flatten()
        .min()
    {
        let end = start + web_end(&rest[start..]);
        let url = &rest[start..end];
        if url.ends_with("//") || url.ends_with("http") || url.ends_with("https") {
            break;
        }
        if start > 0 {
            spans.push(Span::new(&rest[..start]));
        }
        spans.push(Span::new(url).link(url));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        spans.push(Span::new(rest));
    }
    spans
}

pub fn body(text: &str) -> Node {
    if is_markdown(text) {
        return markdown(text).into();
    }
    Text {
        selectable: true,
        ..Text::rich(spans(text))
    }
    .into()
}

pub fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}
