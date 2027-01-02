//! `text/v1`: what is worth doing once in the main program because it needs a large dictionary
//! or parser.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// The service name.
pub const SERVICE: &str = "text/v1";

/// The most texts in one call.
pub const MAX_TEXTS: usize = 500;
/// How many characters of each text `pinyin` reads; the rest is left out. `simplify` and
/// `to_traditional` work on the whole of a text.
pub const MAX_CHARS: usize = 4_000;

/// 一次最多接收 256 KiB 的 HTML，按 UTF-8 计。
pub const MAX_HTML_BYTES: usize = 256 * 1024;
/// 基准网址和单条链接各自的字节上限。
pub const MAX_LINK_BYTES: usize = 2048;
/// 最多跟踪的标签层数。
pub const MAX_HTML_DEPTH: usize = 64;
/// 所有正文、链接文字和网址合计的 UTF-8 字节上限。
pub const MAX_ARTICLE_BYTES: usize = 32 * 1024;
/// 一份正文最多保留的块数。
pub const MAX_ARTICLE_BLOCKS: usize = 128;
/// 一份正文最多保留的链接数。
pub const MAX_ARTICLE_LINKS: usize = 64;

/// 插件已经拿到的 HTML。主程序不取网页或图片。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HtmlRequest {
    /// 必填。空字符串也能解析。
    pub html: String,
    /// 用来补全相对链接。省略、null 或无效时只认绝对网址。忽略文档里的 base 标签。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

impl HtmlRequest {
    pub fn new(html: impl Into<String>) -> Self {
        Self { html: html.into(), base_url: None }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    /// 超出输入上限时返回 bad-params。
    pub fn check_size(&self) -> fuyu_system_base::Result<()> {
        if self.html.len() > MAX_HTML_BYTES {
            return Err(fuyu_system_base::Error::invalid(format!("HTML exceeds {MAX_HTML_BYTES} bytes")));
        }
        if self.base_url.as_ref().is_some_and(|url| url.len() > MAX_LINK_BYTES) {
            return Err(fuyu_system_base::Error::invalid(format!("baseUrl exceeds {MAX_LINK_BYTES} bytes")));
        }
        Ok(())
    }
}

/// 链接文字也留在原句中。只在用户点击时打开 url。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ArticleLink {
    pub label: String,
    /// 已补全的 HTTP 或 HTTPS 网址。
    pub url: String,
}

impl ArticleLink {
    pub fn new(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self { label: label.into(), url: url.into() }
    }
}

/// 未知类型只显示文字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum ArticleKind {
    Heading,
    Paragraph,
    ListItem,
    #[serde(other)]
    Unknown,
}

/// 一块连续的正文。文字和按钮标题均按纯文本显示，不能交给 Markdown 或 HTML。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ArticleBlock {
    pub kind: ArticleKind,
    /// 保留块内换行，合并其他空白。
    pub text: String,
    /// 按出现顺序排列。没有可用网址的链接只保留文字。
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub links: Vec<ArticleLink>,
}

impl ArticleBlock {
    pub fn new(kind: ArticleKind, text: impl Into<String>) -> Self {
        Self { kind, text: text.into(), links: Vec::new() }
    }
}

fuyu_api::setters!(ArticleBlock { with_links => links: Vec<ArticleLink> });

/// 按原文顺序返回。blocks 为空且 truncated 为假，表示没有可显示的正文。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Article {
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub blocks: Vec<ArticleBlock>,
    /// 碰到解析或输出上限，只保留已读到的部分。
    pub truncated: bool,
}

impl Article {
    pub const fn new(blocks: Vec<ArticleBlock>) -> Self {
        Self { blocks, truncated: false }
    }
}

fuyu_api::setters!(Article { with_truncated => truncated: bool });

/// A batch of texts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Texts {
    /// At most [`MAX_TEXTS`].
    pub texts: Vec<String>,
}

impl Texts {
    pub const fn new(texts: Vec<String>) -> Self {
        Self { texts }
    }
}

/// The pinyin of the Chinese characters of one text, without tones, `v` for `ü`. Everything that
/// is not a Chinese character is left out, so both are empty for a text without any. A character
/// with several readings gets the one of the word it stands in, as in `yinyue` and `yinhang`, and
/// its common one outside a known word. Words are known in simplified characters. A rare
/// character from the CJK extension blocks may be left out too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Spelling {
    /// Every syllable in full: `zhongwen`.
    pub full: String,
    /// The first letter of every syllable: `zw`.
    pub initials: String,
}

impl Spelling {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Spelling { with_full => full: String, with_initials => initials: String });

service! {
    /// Text work that needs a large dictionary or parser.
    pub trait Text as TextV1 = "text/v1" {
        /// Spell the Chinese characters of each text, in the order given.
        async fn pinyin(Texts) -> Vec<Spelling>;
        /// Turn the traditional Chinese characters of each text into simplified ones, one answer
        /// per text, in the order given. An answer has as many characters as its text, so a
        /// position in one holds in the other. Characters are read by the word they stand in:
        /// `乾淨` becomes `干净` and `乾隆` stays. `著` becomes `着` except in words such as
        /// `显著`, and `妳` becomes `你`. What has no simplified form stays as it is, and so does
        /// a whole line that has Japanese kana in it.
        async fn simplify(Texts) -> Vec<String>;
        /// Turn the simplified Chinese characters of each text into traditional ones, one answer
        /// per text, in the order given. An answer has as many characters as its text, so a
        /// position in one holds in the other. Characters are chosen by the word they stand in:
        /// `头发` becomes `頭髮` and `发现` becomes `發現`; `干净` becomes `乾淨` and `干活`
        /// becomes `幹活`. What has no traditional form stays as it is, and so does a whole line
        /// that has Japanese kana in it. Older hosts may return `unsupported` or `no-method`.
        async fn to_traditional(Texts) -> Vec<String>;
        /// Read one TOML document. A table comes back as an object, a date or time as an object
        /// that holds its text, a number JSON cannot hold as null. `None` for what is not TOML.
        async fn toml(String) -> Option<Value>;
        /// 离线提取 HTML 正文。旧服务可能回 unsupported 或 no-method，插件可显示原有的纯文字。
        async fn html(HtmlRequest) -> Article;
    }
}

/// Text work for plugin tests: it records what was asked and answers with what was queued by
/// [`FakeText::answer`], [`FakeText::answer_simplify`] and [`FakeText::answer_to_traditional`];
/// with nothing queued every spelling is empty and every text comes back unchanged. `toml` really
/// reads the document.
#[derive(Default)]
pub struct FakeText {
    asked: Mutex<Vec<Texts>>,
    answers: Mutex<VecDeque<Vec<Spelling>>>,
    asked_to_simplify: Mutex<Vec<Texts>>,
    simplified: Mutex<VecDeque<Vec<String>>>,
    asked_to_traditional: Mutex<Vec<Texts>>,
    traditional: Mutex<VecDeque<Vec<String>>>,
    asked_html: Mutex<Vec<HtmlRequest>>,
    articles: Mutex<VecDeque<Article>>,
}

impl FakeText {
    /// 排入下一次 html 的答复。未安排答复时返回空正文。
    pub fn answer_html(&self, article: Article) {
        self.articles.lock().unwrap_or_else(PoisonError::into_inner).push_back(article);
    }

    /// 已接收的 HTML 请求。
    pub fn asked_html(&self) -> Vec<HtmlRequest> {
        self.asked_html.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Queue the answer of the next call.
    pub fn answer(&self, spellings: Vec<Spelling>) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(spellings);
    }

    /// Queue the answer of the next `simplify` call.
    pub fn answer_simplify(&self, texts: Vec<String>) {
        self.simplified
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(texts);
    }

    /// Every `simplify` call made so far.
    pub fn asked_to_simplify(&self) -> Vec<Texts> {
        self.asked_to_simplify
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Queue the answer of the next `to_traditional` call.
    pub fn answer_to_traditional(&self, texts: Vec<String>) {
        self.traditional
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(texts);
    }

    /// Every `to_traditional` call made so far.
    pub fn asked_to_traditional(&self) -> Vec<Texts> {
        self.asked_to_traditional
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every `pinyin` call made so far.
    pub fn asked(&self) -> Vec<Texts> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Text for FakeText {
    fn html(&self, _caller: Caller, request: HtmlRequest) -> BoxFuture<'_, Result<Article, Failure>> {
        Box::pin(async move {
            request.check_size()?;
            self.asked_html.lock().unwrap_or_else(PoisonError::into_inner).push(request);
            let mut articles = self.articles.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(articles.pop_front().unwrap_or_default())
        })
    }

    fn pinyin(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        Box::pin(async move {
            let count = request.texts.len();
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            Ok(answer.unwrap_or_else(|| vec![Spelling::default(); count]))
        })
    }

    fn simplify(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move {
            let unchanged = request.texts.clone();
            self.asked_to_simplify
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .simplified
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            Ok(answer.unwrap_or(unchanged))
        })
    }

    fn to_traditional(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move {
            let unchanged = request.texts.clone();
            self.asked_to_traditional
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .traditional
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            Ok(answer.unwrap_or(unchanged))
        })
    }

    fn toml(&self, _caller: Caller, document: String) -> BoxFuture<'_, Result<Option<Value>, Failure>> {
        Box::pin(async move { Ok(::toml::from_str(document.trim_start_matches('\u{feff}')).ok()) })
    }
}
