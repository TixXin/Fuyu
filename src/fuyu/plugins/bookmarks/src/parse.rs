use std::collections::BTreeMap;

use fuyu_system_base::timer::Pace;

use crate::model::{Bookmark, Browser, MAX_DEPTH, chrome_time, is_web_link, make_bookmark_id};

const PACE_STEP: usize = 16 * 1024;
const SKIP_MAX_DEPTH: usize = 256;

struct FolderNode {
    parent: Option<usize>,
    name: String,
    depth: usize,
    is_url: bool,
}

struct RawBookmark {
    folder_parent: Option<usize>,
    title: String,
    url: String,
    raw_id: Option<String>,
    added_at: Option<i64>,
}

struct NodeFrame {
    depth: usize,
    folder_id: usize,
    node_type: Option<String>,
    name: Option<String>,
    url: Option<String>,
    guid: Option<String>,
    id: Option<String>,
    date_added: Option<String>,
    expect_first: bool,
    in_children: bool,
    children_first: bool,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    last_paced: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0, last_paced: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn skip_ws(&mut self) {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, wanted: u8) -> Result<(), ()> {
        if self.bump() == Some(wanted) { Ok(()) } else { Err(()) }
    }

    fn take_paced_delta(&mut self) -> usize {
        if self.pos.saturating_sub(self.last_paced) >= PACE_STEP {
            let delta = self.pos - self.last_paced;
            self.last_paced = self.pos;
            delta
        } else {
            0
        }
    }

    fn read_hex4(&mut self) -> Result<u16, ()> {
        let mut value = 0_u16;
        for _ in 0..4 {
            let digit = match self.bump() {
                Some(b @ b'0'..=b'9') => u16::from(b - b'0'),
                Some(b @ b'a'..=b'f') => u16::from(b - b'a' + 10),
                Some(b @ b'A'..=b'F') => u16::from(b - b'A' + 10),
                _ => return Err(()),
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn read_string(&mut self) -> Result<String, ()> {
        self.expect(b'"')?;
        let mut out = String::new();
        let mut start = self.pos;
        while let Some(byte) = self.peek() {
            if byte == b'"' {
                let slice = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| ())?;
                out.push_str(slice);
                self.pos += 1;
                return Ok(out);
            }
            if byte == b'\\' {
                let slice = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| ())?;
                out.push_str(slice);
                self.pos += 1;
                match self.bump() {
                    Some(b'"') => out.push('"'),
                    Some(b'\\') => out.push('\\'),
                    Some(b'/') => out.push('/'),
                    Some(b'b') => out.push('\u{0008}'),
                    Some(b'f') => out.push('\u{000C}'),
                    Some(b'n') => out.push('\n'),
                    Some(b'r') => out.push('\r'),
                    Some(b't') => out.push('\t'),
                    Some(b'u') => {
                        let first = self.read_hex4()?;
                        if (0xD800..=0xDBFF).contains(&first) {
                            if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                                return Err(());
                            }
                            let second = self.read_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&second) {
                                return Err(());
                            }
                            let code = 0x1_0000 + ((u32::from(first - 0xD800) << 10) | u32::from(second - 0xDC00));
                            out.push(char::from_u32(code).ok_or(())?);
                        } else if (0xDC00..=0xDFFF).contains(&first) {
                            return Err(());
                        } else {
                            out.push(char::from_u32(u32::from(first)).ok_or(())?);
                        }
                    }
                    _ => return Err(()),
                }
                start = self.pos;
                continue;
            }
            if byte < 0x20 {
                return Err(());
            }
            self.pos += 1;
        }
        Err(())
    }

    fn skip_string(&mut self) -> Result<(), ()> {
        self.read_string().map(drop)
    }

    fn skip_number(&mut self) -> Result<(), ()> {
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.bump() {
            Some(b'0') => {}
            Some(b'1'..=b'9') => {
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err(()),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(());
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                return Err(());
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        Ok(())
    }

    fn skip_literal(&mut self, literal: &[u8]) -> Result<(), ()> {
        if self.bytes.get(self.pos..self.pos + literal.len()) == Some(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn skip_value(&mut self) -> Result<(), ()> {
        let mut containers: Vec<u8> = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'{') => {
                    if containers.len() >= SKIP_MAX_DEPTH {
                        return Err(());
                    }
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        self.pos += 1;
                    } else {
                        containers.push(b'}');
                        self.skip_string()?;
                        self.skip_ws();
                        self.expect(b':')?;
                        continue;
                    }
                }
                Some(b'[') => {
                    if containers.len() >= SKIP_MAX_DEPTH {
                        return Err(());
                    }
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        self.pos += 1;
                    } else {
                        containers.push(b']');
                        continue;
                    }
                }
                Some(b'"') => self.skip_string()?,
                Some(b't') => self.skip_literal(b"true")?,
                Some(b'f') => self.skip_literal(b"false")?,
                Some(b'n') => self.skip_literal(b"null")?,
                Some(b'-' | b'0'..=b'9') => self.skip_number()?,
                _ => return Err(()),
            }
            loop {
                let Some(&close) = containers.last() else {
                    return Ok(());
                };
                self.skip_ws();
                match self.peek() {
                    Some(byte) if byte == close => {
                        self.pos += 1;
                        containers.pop();
                    }
                    Some(b',') => {
                        self.pos += 1;
                        self.skip_ws();
                        if close == b'}' {
                            self.skip_string()?;
                            self.skip_ws();
                            self.expect(b':')?;
                        }
                        break;
                    }
                    _ => return Err(()),
                }
            }
        }
    }
}

fn push_node(folders: &mut Vec<FolderNode>, stack: &mut Vec<NodeFrame>, depth: usize, parent: Option<usize>) {
    let folder_id = folders.len();
    folders.push(FolderNode { parent, name: String::new(), depth, is_url: false });
    stack.push(NodeFrame {
        depth,
        folder_id,
        node_type: None,
        name: None,
        url: None,
        guid: None,
        id: None,
        date_added: None,
        expect_first: true,
        in_children: false,
        children_first: false,
    });
}

fn step_node(
    cursor: &mut Cursor<'_>,
    folders: &mut Vec<FolderNode>,
    stack: &mut Vec<NodeFrame>,
    raw: &mut Vec<RawBookmark>,
) -> Result<(), ()> {
    let Some(frame) = stack.last_mut() else {
        return Ok(());
    };
    if frame.in_children {
        cursor.skip_ws();
        if cursor.peek() == Some(b']') {
            cursor.pos += 1;
            frame.in_children = false;
            return Ok(());
        }
        if !frame.children_first {
            cursor.expect(b',')?;
            cursor.skip_ws();
        }
        frame.children_first = false;
        let child_depth = frame.depth + 1;
        let parent = frame.folder_id;
        if cursor.peek() == Some(b'{') && child_depth <= MAX_DEPTH {
            cursor.pos += 1;
            push_node(folders, stack, child_depth, Some(parent));
        } else {
            cursor.skip_value()?;
        }
        return Ok(());
    }
    cursor.skip_ws();
    if cursor.peek() == Some(b'}') {
        cursor.pos += 1;
        let done = stack.pop().ok_or(())?;
        let is_url = done.node_type.as_deref() == Some("url");
        folders[done.folder_id].name = done.name.clone().unwrap_or_default();
        folders[done.folder_id].is_url = is_url;
        if is_url
            && let Some(url) = done.url
            && is_web_link(&url)
        {
            let title = done.name.filter(|name| !name.is_empty()).unwrap_or_else(|| url.clone());
            let raw_id = done.guid.or(done.id);
            let added_at = done.date_added.as_deref().and_then(chrome_time);
            raw.push(RawBookmark { folder_parent: folders[done.folder_id].parent, title, url, raw_id, added_at });
        }
        return Ok(());
    }
    if !frame.expect_first {
        cursor.expect(b',')?;
        cursor.skip_ws();
    }
    frame.expect_first = false;
    let key = cursor.read_string()?;
    cursor.skip_ws();
    cursor.expect(b':')?;
    cursor.skip_ws();
    match key.as_str() {
        "type" if cursor.peek() == Some(b'"') => frame.node_type = Some(cursor.read_string()?),
        "name" if cursor.peek() == Some(b'"') => frame.name = Some(cursor.read_string()?),
        "url" if cursor.peek() == Some(b'"') => frame.url = Some(cursor.read_string()?),
        "guid" if cursor.peek() == Some(b'"') => frame.guid = Some(cursor.read_string()?),
        "id" if cursor.peek() == Some(b'"') => frame.id = Some(cursor.read_string()?),
        "date_added" if cursor.peek() == Some(b'"') => frame.date_added = Some(cursor.read_string()?),
        "children" if cursor.peek() == Some(b'[') => {
            cursor.pos += 1;
            frame.in_children = true;
            frame.children_first = true;
        }
        _ => cursor.skip_value()?,
    }
    Ok(())
}

fn resolve_folder(folders: &[FolderNode], mut parent: Option<usize>) -> Option<Vec<String>> {
    let mut path = Vec::new();
    while let Some(idx) = parent {
        let node = &folders[idx];
        if node.is_url {
            return None;
        }
        if node.depth > 0 {
            path.push(node.name.clone());
        }
        parent = node.parent;
    }
    path.reverse();
    Some(path)
}

fn finish_bookmarks(folders: &[FolderNode], raw: Vec<RawBookmark>, browser: Browser, profile: &str) -> Vec<Bookmark> {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let Some(folder) = resolve_folder(folders, item.folder_parent) else {
            continue;
        };
        let base_id = make_bookmark_id(browser, profile, item.raw_id.as_deref(), &item.url);
        let count = seen.entry(base_id.clone()).or_insert(0);
        *count += 1;
        let id = if *count == 1 { base_id } else { format!("{base_id}#{count}") };
        out.push(Bookmark {
            id,
            title: item.title,
            url: item.url,
            folder,
            browser,
            profile: profile.to_owned(),
            added_at: item.added_at,
        });
    }
    out
}

pub fn parse_bookmarks(text: &str, browser: Browser, profile: &str) -> Vec<Bookmark> {
    parse_sync(text.as_bytes(), browser, profile).unwrap_or_default()
}

fn parse_sync(bytes: &[u8], browser: Browser, profile: &str) -> Result<Vec<Bookmark>, ()> {
    let mut cursor = Cursor::new(bytes);
    let mut folders = Vec::new();
    let mut raw = Vec::new();
    cursor.skip_ws();
    cursor.expect(b'{')?;
    let mut first = true;
    loop {
        cursor.skip_ws();
        if cursor.peek() == Some(b'}') {
            cursor.pos += 1;
            break;
        }
        if !first {
            cursor.expect(b',')?;
            cursor.skip_ws();
        }
        first = false;
        let key = cursor.read_string()?;
        cursor.skip_ws();
        cursor.expect(b':')?;
        cursor.skip_ws();
        if key == "roots" && cursor.peek() == Some(b'{') {
            cursor.pos += 1;
            let mut root_first = true;
            loop {
                cursor.skip_ws();
                if cursor.peek() == Some(b'}') {
                    cursor.pos += 1;
                    break;
                }
                if !root_first {
                    cursor.expect(b',')?;
                    cursor.skip_ws();
                }
                root_first = false;
                cursor.skip_string()?;
                cursor.skip_ws();
                cursor.expect(b':')?;
                cursor.skip_ws();
                if cursor.peek() == Some(b'{') {
                    cursor.pos += 1;
                    let mut stack = Vec::new();
                    push_node(&mut folders, &mut stack, 0, None);
                    while !stack.is_empty() {
                        step_node(&mut cursor, &mut folders, &mut stack, &mut raw)?;
                    }
                } else {
                    cursor.skip_value()?;
                }
            }
        } else {
            cursor.skip_value()?;
        }
    }
    cursor.skip_ws();
    if cursor.pos != cursor.bytes.len() {
        return Err(());
    }
    Ok(finish_bookmarks(&folders, raw, browser, profile))
}

pub async fn parse_bookmarks_paced(bytes: &[u8], browser: Browser, profile: &str, pace: &mut Pace) -> Vec<Bookmark> {
    parse_async(bytes, browser, profile, pace).await.unwrap_or_default()
}

async fn parse_async(bytes: &[u8], browser: Browser, profile: &str, pace: &mut Pace) -> Result<Vec<Bookmark>, ()> {
    let mut cursor = Cursor::new(bytes);
    let mut folders = Vec::new();
    let mut raw = Vec::new();
    cursor.skip_ws();
    cursor.expect(b'{')?;
    let mut first = true;
    loop {
        let delta = cursor.take_paced_delta();
        if delta > 0 {
            pace.spend(delta).await;
        }
        cursor.skip_ws();
        if cursor.peek() == Some(b'}') {
            cursor.pos += 1;
            break;
        }
        if !first {
            cursor.expect(b',')?;
            cursor.skip_ws();
        }
        first = false;
        let key = cursor.read_string()?;
        cursor.skip_ws();
        cursor.expect(b':')?;
        cursor.skip_ws();
        if key == "roots" && cursor.peek() == Some(b'{') {
            cursor.pos += 1;
            let mut root_first = true;
            loop {
                let delta = cursor.take_paced_delta();
                if delta > 0 {
                    pace.spend(delta).await;
                }
                cursor.skip_ws();
                if cursor.peek() == Some(b'}') {
                    cursor.pos += 1;
                    break;
                }
                if !root_first {
                    cursor.expect(b',')?;
                    cursor.skip_ws();
                }
                root_first = false;
                cursor.skip_string()?;
                cursor.skip_ws();
                cursor.expect(b':')?;
                cursor.skip_ws();
                if cursor.peek() == Some(b'{') {
                    cursor.pos += 1;
                    let mut stack = Vec::new();
                    push_node(&mut folders, &mut stack, 0, None);
                    while !stack.is_empty() {
                        step_node(&mut cursor, &mut folders, &mut stack, &mut raw)?;
                        let delta = cursor.take_paced_delta();
                        if delta > 0 {
                            pace.spend(delta).await;
                        }
                    }
                } else {
                    cursor.skip_value()?;
                }
            }
        } else {
            cursor.skip_value()?;
        }
    }
    cursor.skip_ws();
    if cursor.pos != cursor.bytes.len() {
        return Err(());
    }
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = Vec::with_capacity(raw.len());
    for (idx, item) in raw.into_iter().enumerate() {
        if idx > 0 && idx % 256 == 0 {
            pace.spend(PACE_STEP).await;
        }
        let Some(folder) = resolve_folder(&folders, item.folder_parent) else {
            continue;
        };
        let base_id = make_bookmark_id(browser, profile, item.raw_id.as_deref(), &item.url);
        let count = seen.entry(base_id.clone()).or_insert(0);
        *count += 1;
        let id = if *count == 1 { base_id } else { format!("{base_id}#{count}") };
        out.push(Bookmark {
            id,
            title: item.title,
            url: item.url,
            folder,
            browser,
            profile: profile.to_owned(),
            added_at: item.added_at,
        });
    }
    Ok(out)
}
