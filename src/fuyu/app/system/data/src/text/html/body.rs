use std::mem;

use fuyu_system_data::text::{
    Article, ArticleBlock, ArticleKind, ArticleLink, MAX_ARTICLE_BLOCKS, MAX_ARTICLE_BYTES,
    MAX_ARTICLE_LINKS,
};

#[derive(Default)]
pub(super) struct Body {
    pub article: Article,
    text: String,
    separator: Option<char>,
    links: Vec<ArticleLink>,
    anchor: Option<(usize, String)>,
    bytes: usize,
    link_count: usize,
}

impl Body {
    pub fn write(&mut self, text: &str) {
        for ch in text.chars() {
            if ch.is_whitespace() {
                if !self.text.is_empty() {
                    self.separator.get_or_insert(' ');
                }
                continue;
            }
            if ch.is_control() {
                continue;
            }
            let cost = ch.len_utf8() + usize::from(self.separator.is_some());
            if self.article.blocks.len() >= MAX_ARTICLE_BLOCKS || self.bytes + cost > MAX_ARTICLE_BYTES {
                self.article.truncated = true;
                break;
            }
            if let Some(separator) = self.separator.take() {
                self.text.push(separator);
            }
            self.text.push(ch);
            self.bytes += cost;
        }
    }

    pub fn line_break(&mut self) {
        if !self.text.is_empty() {
            self.separator = Some('\n');
        }
    }

    pub fn write_pre(&mut self, text: &str) {
        let mut parts = text.split('\n');
        if let Some(first) = parts.next() {
            self.write(first);
        }
        for part in parts {
            if self.article.truncated {
                break;
            }
            self.line_break();
            self.write(part);
        }
    }

    pub fn start_link(&mut self, url: String) {
        self.anchor = Some((self.text.len(), url));
    }

    pub fn end_link(&mut self) {
        self.keep_link();
        self.anchor = None;
    }

    fn keep_link(&mut self) {
        let Some((start, url)) = &mut self.anchor else {
            return;
        };
        let label = self.text[*start..].trim();
        *start = 0;
        if label.is_empty() || self.article.truncated {
            return;
        }
        let cost = label.len() + url.len();
        if self.link_count >= MAX_ARTICLE_LINKS || self.bytes + cost > MAX_ARTICLE_BYTES {
            self.article.truncated = true;
            return;
        }
        self.links.push(ArticleLink::new(label, url.as_str()));
        self.bytes += cost;
        self.link_count += 1;
    }

    pub fn finish_block(&mut self, kind: ArticleKind) {
        if self.text.is_empty() {
            return;
        }
        self.keep_link();
        let block = ArticleBlock::new(kind, mem::take(&mut self.text))
            .with_links(mem::take(&mut self.links));
        self.article.blocks.push(block);
        self.separator = None;
    }
}
