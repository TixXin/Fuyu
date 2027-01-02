mod body;

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use app_system_base::Result;
use fuyu_system_data::text::{Article, ArticleKind, HtmlRequest, MAX_HTML_DEPTH, MAX_LINK_BYTES};
use html5ever::{
    LocalName,
    tokenizer::{
        BufferQueue, EndTag, Tag, Token, TokenSink, TokenSinkResult, Tokenizer,
        states::{Rawtext, Rcdata, ScriptData},
    },
};
use url::Url;

use body::Body;

const CHUNK: usize = 1024;
const MAX_PENDING: usize = 16 * 1024;
const MAX_TIME: Duration = Duration::from_millis(500);

pub(super) fn extract(request: HtmlRequest) -> Result<Article> {
    request.check_size()?;
    let started = Instant::now();
    let reader = Reader {
        base: request.base_url.as_deref().and_then(|s| web_url(s, None)),
        ..Reader::default()
    };
    let mut parser = Tokenizer::new(reader, Default::default());
    let mut queue = BufferQueue::default();
    let mut remaining = request.html.as_str();
    let mut pending = 0;
    while !remaining.is_empty() && !parser.sink.body.article.truncated {
        let (chunk, rest) = remaining.split_at(remaining.floor_char_boundary(CHUNK));
        remaining = rest;
        queue.push_back(chunk.into());
        parser.sink.progressed = false;
        let _ = parser.feed(&mut queue);
        pending = if parser.sink.progressed { 0 } else { pending + chunk.len() };
        if pending >= MAX_PENDING || (!remaining.is_empty() && started.elapsed() >= MAX_TIME) {
            parser.sink.body.article.truncated = true;
        }
    }
    if !parser.sink.body.article.truncated {
        parser.end();
    }
    parser.sink.finish_block();
    Ok(parser.sink.body.article)
}

fn web_url(raw: &str, base: Option<&Url>) -> Option<Url> {
    let raw = raw.trim_matches(' ');
    if raw.is_empty() || raw.len() > MAX_LINK_BYTES || raw.contains(['\\', '\u{fffd}'])
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let authority = match raw.split_once(':') {
        Some((scheme, rest)) if !scheme.contains(['/', '?', '#']) => {
            if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
                return None;
            }
            Some(rest.strip_prefix("//")?)
        }
        _ => raw.strip_prefix("//"),
    };
    if let Some(rest) = authority {
        let host = rest.split(['/', '?', '#']).next()?;
        if host.is_empty() || host.contains('@') {
            return None;
        }
    }
    let url = Url::options().base_url(base).parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= MAX_LINK_BYTES)
        .then_some(url)
}

#[derive(Default)]
struct Reader {
    base: Option<Url>,
    stack: Vec<LocalName>,
    hidden: Option<usize>,
    body: Body,
    progressed: bool,
}

impl TokenSink for Reader {
    type Handle = ();

    fn process_token(&mut self, token: Token, _line: u64) -> TokenSinkResult<()> {
        if self.body.article.truncated || matches!(token, Token::ParseError(_)) {
            return TokenSinkResult::Continue;
        }
        self.progressed = true;
        match token {
            Token::TagToken(tag) if tag.kind == EndTag => self.close(&tag.name),
            Token::TagToken(tag) => return self.open(tag),
            Token::CharacterTokens(text) => {
                if self.in_head() && !text.trim().is_empty() {
                    self.close("head");
                }
                if self.hidden.is_none() {
                    if self.in_pre() {
                        self.body.write_pre(&text);
                    } else {
                        self.body.write(&text);
                    }
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

impl Reader {
    fn in_head(&self) -> bool {
        self.hidden.is_some_and(|at| at + 1 == self.stack.len() && &*self.stack[at] == "head")
    }

    fn in_pre(&self) -> bool {
        self.stack.iter().any(|name| &**name == "pre")
    }

    fn finish_block(&mut self) {
        let kind = self.stack.iter().rev().find_map(|name| match &**name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some(ArticleKind::Heading),
            "li" => Some(ArticleKind::ListItem),
            _ => None,
        });
        self.body.finish_block(kind.unwrap_or(ArticleKind::Paragraph));
    }

    fn close(&mut self, name: &str) {
        let from = self.hidden.unwrap_or(0);
        if let Some(at) = self.stack[from..].iter().rposition(|tag| &**tag == name) {
            self.pop_from(from + at);
        }
    }

    fn pop_from(&mut self, at: usize) {
        if self.hidden == Some(at) {
            self.hidden = None;
        } else if self.hidden.is_none() {
            if self.stack[at..].iter().any(|name| is_block(name)) {
                self.finish_block();
            }
            if self.stack[at..].iter().any(|name| &**name == "a") {
                self.body.end_link();
            }
        }
        self.stack.truncate(at);
    }

    fn open(&mut self, tag: Tag) -> TokenSinkResult<()> {
        let name = &*tag.name;
        if self.in_head() && !matches!(name, "html" | "head" | "base" | "link" | "meta" | "title"
            | "script" | "style" | "template" | "noscript")
        {
            self.close("head");
        }
        if tag.self_closing && (matches!(name, "svg" | "math")
            || self.stack.iter().any(|tag| matches!(&**tag, "svg" | "math")))
        {
            return TokenSinkResult::Continue;
        }
        let void = is_void(name);
        if self.hidden.is_none() {
            if ignored(name) || attribute(&tag, "hidden").is_some()
                || attribute(&tag, "aria-hidden").is_some_and(|v| v.eq_ignore_ascii_case("true"))
            {
                if !void {
                    self.hidden = Some(self.stack.len());
                }
            } else {
                self.visible_tag(&tag);
            }
        }
        if !void {
            if self.stack.len() >= MAX_HTML_DEPTH {
                self.body.article.truncated = true;
                return TokenSinkResult::Continue;
            }
            self.stack.push(tag.name.clone());
        }
        match name {
            "script" => TokenSinkResult::RawData(ScriptData),
            "textarea" | "title" => TokenSinkResult::RawData(Rcdata),
            "style" | "iframe" | "noscript" | "noembed" | "noframes" | "xmp" => {
                TokenSinkResult::RawData(Rawtext)
            }
            "plaintext" => TokenSinkResult::Plaintext,
            _ => TokenSinkResult::Continue,
        }
    }

    fn visible_tag(&mut self, tag: &Tag) {
        let name = &*tag.name;
        if is_block(name) {
            self.close("p");
            if name == "li"
                && let Some(at) = self.stack.iter().rposition(|tag| matches!(&**tag, "li" | "ul" | "ol"))
                && &*self.stack[at] == "li"
            {
                self.pop_from(at);
            }
            self.finish_block();
        }
        match name {
            "br" => self.body.line_break(),
            "img" => {
                if let Some(alt) = attribute(tag, "alt") {
                    self.body.write(alt);
                }
            }
            "a" => {
                self.close("a");
                if let Some(url) = attribute(tag, "href").and_then(|s| web_url(s, self.base.as_ref())) {
                    self.body.start_link(url.into());
                }
            }
            _ => {}
        }
    }
}

fn attribute<'a>(tag: &'a Tag, name: &str) -> Option<&'a str> {
    tag.attrs.iter().find(|attr| &*attr.name.local == name).map(|attr| &*attr.value)
}

fn is_void(name: &str) -> bool {
    matches!(name, "area" | "base" | "br" | "col" | "embed" | "frame" | "hr" | "img" | "input"
        | "link" | "meta" | "param" | "source" | "track" | "wbr")
}

fn ignored(name: &str) -> bool {
    matches!(name, "head" | "title" | "script" | "style" | "template" | "noscript" | "form"
        | "input" | "button" | "select" | "option" | "optgroup" | "textarea" | "label" | "fieldset"
        | "datalist" | "output" | "meter" | "progress" | "object" | "applet" | "iframe" | "frameset"
        | "noembed" | "noframes" | "video" | "audio" | "canvas" | "svg" | "math" | "xmp" | "plaintext")
}

fn is_block(name: &str) -> bool {
    matches!(name, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "div" | "section" | "article"
        | "main" | "header" | "footer" | "nav" | "aside" | "address" | "blockquote" | "pre"
        | "figure" | "figcaption" | "ul" | "ol" | "li" | "dl" | "dt" | "dd" | "hr" | "details"
        | "summary" | "table" | "tr" | "td" | "th")
}
