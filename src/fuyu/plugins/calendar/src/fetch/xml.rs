#[derive(Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub href: String,
    pub displayname: Option<String>,
    pub color: Option<String>,
    pub calendar_data: Vec<String>,
    pub is_calendar: bool,
    pub principal: Option<String>,
    pub home: Option<String>,
}

fn color(written: &str) -> Option<String> {
    let hex = written.trim().strip_prefix('#')?;
    let ok = matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| format!("#{}", hex[..6].to_ascii_lowercase()))
}

fn entities(raw: &str, out: &mut String) {
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        match name {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ => {
                let code = name.strip_prefix('#').and_then(|code| match code.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => code.parse().ok(),
                });
                out.extend(code.and_then(char::from_u32));
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
}

fn local(tag: &str) -> String {
    let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
    name.rsplit(':').next().unwrap_or("").to_ascii_lowercase()
}

fn close(name: &str, stack: &[String], text: &str, response: &mut Response) {
    let parent = stack.last().map(String::as_str);
    let inside = |wanted: &str| stack.iter().any(|open| open == wanted);
    match name {
        "href" if parent == Some("response") => response.href = text.trim().to_owned(),
        "href" if inside("current-user-principal") => response.principal = Some(text.trim().to_owned()),
        "href" if inside("calendar-home-set") => response.home = Some(text.trim().to_owned()),
        "displayname" if parent == Some("prop") && !text.trim().is_empty() => response.displayname = Some(text.trim().to_owned()),
        "calendar-color" if parent == Some("prop") => response.color = color(text).or(response.color.take()),
        "calendar-data" => response.calendar_data.push(text.to_owned()),
        "calendar" if inside("resourcetype") => response.is_calendar = true,
        _ => {}
    }
}

pub fn multistatus(xml: &str) -> Vec<Response> {
    let mut responses = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut current: Option<Response> = None;
    let mut text = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        entities(&rest[..at], &mut text);
        rest = &rest[at..];
        if let Some(data) = rest.strip_prefix("<![CDATA[") {
            let Some(end) = data.find("]]>") else { break };
            text.push_str(&data[..end]);
            rest = &data[end + 3..];
            continue;
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            let Some(end) = comment.find("-->") else { break };
            rest = &comment[end + 3..];
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let name = local(closing);
            stack.pop();
            if let Some(response) = current.as_mut() {
                close(&name, &stack, &text, response);
            }
            if name == "response" {
                responses.extend(current.take());
            }
        } else {
            let name = local(tag);
            if tag.ends_with('/') {
                if name == "calendar" && stack.iter().any(|open| open == "resourcetype")
                    && let Some(response) = current.as_mut()
                {
                    response.is_calendar = true;
                }
                continue;
            }
            if name == "response" {
                current = Some(Response::default());
            }
            if stack.len() > 64 {
                break;
            }
            stack.push(name);
        }
        text.clear();
    }
    responses
}
