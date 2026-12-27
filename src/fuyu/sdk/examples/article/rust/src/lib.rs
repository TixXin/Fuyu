use std::mem;

use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{List, button, column, row_item, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Row, Surface, Texts};
use fuyu_system_data::text::{Article, ArticleBlock, ArticleKind, ArticleLink, HtmlRequest, Text, TextV1};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Sample {
    plain: String,
    #[serde(flatten)]
    request: HtmlRequest,
}

#[derive(Default, Serialize, Deserialize)]
pub struct ArticlePage {
    #[serde(skip)]
    plain: String,
    #[serde(skip)]
    article: Option<Article>,
    #[serde(skip)]
    open_failed: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Received(Result<Article, Failure>),
    Open(usize, usize),
    Opened(Result<(), Failure>),
}

fn links(block: &ArticleBlock) -> &[ArticleLink] {
    match block.kind {
        ArticleKind::Heading | ArticleKind::Paragraph | ArticleKind::ListItem => &block.links,
        _ => &[],
    }
}

impl Plugin for ArticlePage {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        let sample: Sample = serde_json::from_str(include_str!("../../sample.json")).expect("sample");
        self.plain = sample.plain;
        let service = cx.client::<TextV1>();
        cx.run(async move { service.html(Caller::default(), sample.request).await }, Act::Received);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Received(result) => self.article = result.ok(),
            Act::Open(block, index) => {
                let Some(link) = self.article.as_ref()
                    .and_then(|article| article.blocks.get(block))
                    .and_then(|block| links(block).get(index))
                else {
                    return;
                };
                if !link.url.starts_with("https://") && !link.url.starts_with("http://") {
                    return;
                }
                let request = Open::new(link.url.clone());
                let shell = cx.service::<ShellIntegrationV1>();
                cx.run(async move { shell.open(Caller::default(), request).await }, Act::Opened);
            }
            Act::Opened(result) => self.open_failed = result.is_err(),
        }
    }

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        let Some(article) = &self.article else {
            return text(&self.plain).into();
        };
        if !env.supports_node("stack") || !env.supports_node("list") || !env.supports_node("button") {
            return text(&self.plain).into();
        }
        let mut nodes = Vec::<Node>::new();
        if self.open_failed {
            nodes.push(text(env.t("failed")).into());
        }
        if article.truncated {
            nodes.push(text(env.t("cut")).dim().into());
        } else if article.blocks.is_empty() {
            return text(env.t("empty")).into();
        }
        let mut rows = Vec::<Row>::new();
        let flush = |nodes: &mut Vec<Node>, rows: &mut Vec<Row>| {
            if let Some(first) = rows.first() {
                let list = List::of(format!("items-{}", first.id), mem::take(rows));
                nodes.push(list.name(env.t("items")).into());
            }
        };
        for (i, block) in article.blocks.iter().enumerate() {
            let buttons = links(block).iter().enumerate().map(|(j, link)| {
                button(&link.label).with_name(link.url.clone()).on(Act::Open(i, j))
            });
            if block.kind == ArticleKind::ListItem {
                rows.push(row_item(i.to_string(), &block.text).with_buttons(buttons.collect()));
                continue;
            }
            flush(&mut nodes, &mut rows);
            let line = text(&block.text);
            if block.kind == ArticleKind::Heading {
                nodes.push(line.bold().into());
            } else {
                nodes.push(line.into());
            }
            nodes.extend(buttons.map(Node::from));
        }
        flush(&mut nodes, &mut rows);
        column(nodes).into()
    }
}

fuyu_plugin::export!(ArticlePage);
