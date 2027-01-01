use std::{collections::HashSet, rc::Rc};

use gpui::{AnyElement, App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ListAlignment, ListOffset, ListState, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px, relative};

use crate::{
    Choose, Draw, Lang, Radius, Size, Theme, Tone, button::{Button, ButtonStyle}, code::copy_button,
    control::{Cut, Lettered, Ring, plain_key}, markdown::Markdown, stack::bar, text::Text, theme::{lively, unit},
};

#[derive(Clone)]
pub enum Block {
    Text(SharedString),
    Thinking(SharedString),
    Tool(SharedString, SharedString),
    Error(SharedString),
    Content(SharedString, Draw),
}

impl Block {
    fn words(&self) -> String {
        match self {
            Self::Text(text) | Self::Thinking(text) | Self::Error(text) | Self::Content(text, _) => text.to_string(),
            Self::Tool(name, output) => format!("{name}\n{output}"),
        }
    }
}

#[derive(Clone)]
pub struct Turn {
    pub id: SharedString,
    pub author: SharedString,
    pub mine: bool,
    pub blocks: Vec<Block>,
}

pub struct Chat {
    name: SharedString,
    turns: Vec<Turn>,
    writing: bool,
    missing: bool,
    opened: HashSet<(SharedString, usize)>,
    list: ListState,
    focus: FocusHandle,
    away: bool,
    on_link: Option<Choose<SharedString>>,
}

fn tools(lang: Lang, n: usize, first: &SharedString) -> SharedString {
    match (lang, n) {
        (_, 1) => first.clone(),
        (Lang::Zh, _) => format!("工具调用 · {n}").into(),
        (Lang::En, _) => format!("Tool calls · {n}").into(),
    }
}

fn tool_count(blocks: &[Block]) -> usize {
    blocks.iter().take_while(|block| matches!(block, Block::Tool(..))).count()
}

impl Chat {
    pub fn new(name: impl Into<SharedString>, turns: Vec<Turn>, writing: bool, cx: &mut Context<Self>) -> Self {
        let list = ListState::new(turns.len(), ListAlignment::Bottom, px(40.0));
        Self {
            name: name.into(), turns, writing, missing: false, opened: HashSet::new(),
            list, focus: cx.focus_handle(), away: false, on_link: None,
        }
    }

    pub fn on_link(mut self, open: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(Rc::new(open));
        self
    }

    pub fn missing(&mut self, cx: &mut Context<Self>) {
        self.missing = true;
        self.writing = false;
        cx.notify();
    }

    pub fn respec(&mut self, name: SharedString, turns: Vec<Turn>, writing: bool, cx: &mut Context<Self>) {
        let same = self.turns.iter().zip(&turns).take_while(|(a, b)| a.id == b.id).count();
        let keep = (same > 0 && self.away).then(|| self.list.logical_scroll_top());
        self.name = name;
        self.list.splice(same..self.turns.len(), turns.len() - same);
        self.opened.retain(|(id, _)| turns.iter().any(|turn| turn.id == *id));
        self.turns = turns;
        self.writing = writing;
        self.missing = false;
        if same > 0 {
            self.list.remeasure_items(0..same);
        }
        if let Some(top) = keep.filter(|top| top.item_ix < same) {
            self.list.scroll_to(top);
        } else {
            self.bottom();
        }
        cx.notify();
    }

    pub fn replace_tail(&mut self, last: Turn, writing: bool, cx: &mut Context<Self>) {
        let Some(turn) = self.turns.last_mut() else { return };
        *turn = last;
        self.writing = writing;
        self.missing = false;
        let end = self.turns.len();
        self.list.remeasure_items(end - 1..end);
        if !self.away {
            self.bottom();
        }
        cx.notify();
    }

    fn bottom(&mut self) {
        self.away = false;
        self.list.scroll_to(ListOffset { item_ix: self.turns.len(), offset_in_item: px(0.0) });
    }

    fn key(&mut self, key: &str, cx: &mut Context<Self>) {
        let page = self.list.viewport_bounds().size.height * 0.8;
        match key {
            "home" => { self.list.scroll_to(ListOffset::default()); }
            "end" => self.bottom(),
            "up" => { self.list.scroll_by(px(-36.0)); }
            "down" => { self.list.scroll_by(px(36.0)); }
            "pageup" => { self.list.scroll_by(-page); }
            "pagedown" => { self.list.scroll_by(page); }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn tool_button(&self, row: usize, at: usize, title: SharedString, cx: &mut Context<Self>) -> Button {
        let key = (self.turns[row].id.clone(), at);
        let open = self.opened.contains(&key);
        let this = cx.entity().downgrade();
        Button::new(("tools", at), title).size(Size::S).style(ButtonStyle::Ghost)
            .icon(if open { "chevron-down" } else { "chevron-right" }).expanded(open)
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    if !this.opened.remove(&key) {
                        this.opened.insert(key.clone());
                    }
                    this.list.remeasure_items(row..row + 1);
                    cx.notify();
                });
            })
    }

    fn bubble(&self, row: usize, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(turn) = self.turns.get(row) else { return div().into_any_element() };
        let writing = self.writing && row + 1 == self.turns.len();
        let status = if theme.lang == Lang::Zh { "正在输入" } else { "Writing" };
        let author: SharedString = if writing { format!("{} · {status}", turn.author).into() } else { turn.author.clone() };
        let spoken = turn.blocks.iter().filter_map(|block| match block {
            Block::Text(text) | Block::Thinking(text) => Some(text.as_ref()),
            _ => None,
        }).collect::<Vec<&str>>().join("\n");
        let words = turn.blocks.iter().map(Block::words).collect::<Vec<_>>().join("\n\n");
        let copy = copy_button(SharedString::from(format!("copy:{}", turn.id)), words.into(), window, cx);
        let mut card = div().w(relative(0.94)).min_w_0().flex().flex_col().gap(theme.space(Size::S))
            .bg(if turn.mine { theme.wash(Tone::Accent) } else { theme.colors.card })
            .rounded(theme.radius(Radius::Large)).p(theme.space(Size::M))
            .child(div().w_full().flex().items_center().justify_between().gap(theme.space(Size::S))
                .child(div().min_w_0().cut().sized(theme, Size::S).text_color(theme.colors.dim).child(author.clone()))
                .child(copy));
        let mut at = 0;
        while let Some(block) = turn.blocks.get(at) {
            let id = SharedString::from(format!("{}:{at}", turn.id));
            match block {
                Block::Tool(first, _) => {
                    let count = tool_count(&turn.blocks[at..]);
                    card = card.child(self.tool_button(row, at, tools(theme.lang, count, first), cx));
                    if self.opened.contains(&(turn.id.clone(), at)) {
                        for (index, tool) in turn.blocks[at..at + count].iter().enumerate() {
                            card = card.child(Text::plain(("result", at + index), tool.words()).selectable(true).size(Size::S));
                        }
                    }
                    at += count;
                    continue;
                }
                Block::Text(text) | Block::Thinking(text) => {
                    let open = self.on_link.clone();
                    let mut body = Markdown::new(id, text.clone()).writing(writing && at + 1 == turn.blocks.len())
                        .on_link(move |url, window, cx| {
                            if let Some(open) = &open {
                                open(url, window, cx);
                            }
                        });
                    if matches!(block, Block::Thinking(_)) {
                        let thinking = if theme.lang == Lang::Zh { "思考" } else { "Thinking" };
                        card = card.child(Text::plain(("thought", at), thinking).paint(Tone::Dim).size(Size::Xs));
                        body = body.size(Size::S);
                    }
                    card = card.child(body);
                }
                Block::Error(text) => card = card.child(Text::plain(id, text.clone()).selectable(true).paint(Tone::Danger)),
                Block::Content(_, draw) => card = card.child(draw(window, cx)),
            }
            at += 1;
        }
        div().id(turn.id.clone()).role(Role::ListItem).aria_label(author)
            .when(!spoken.is_empty(), |made| made.aria_description(spoken))
            .w_full().min_w_0().flex().pb(theme.space(Size::M)).pr(unit(10.0))
            .when(turn.mine, |made| made.justify_end()).child(card).into_any_element()
    }
}

fn watch(list: ListState, this: Entity<Chat>) -> impl IntoElement {
    canvas(move |_, _, cx| {
        let Some(last) = list.item_count().checked_sub(1) else { return };
        let viewport = list.viewport_bounds();
        if viewport.size.height <= px(0.0) {
            return;
        }
        let away = list.logical_scroll_top().item_ix <= last
            && list.bounds_for_item(last).is_none_or(|item| item.bottom() > viewport.bottom() + px(1.0));
        if this.read(cx).away != away {
            cx.defer(move |cx| this.update(cx, |this, cx| {
                this.away = away;
                cx.notify();
            }));
        }
    }, |_, (), _, _| {}).absolute().size_0()
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let this = cx.entity().downgrade();
        let colors = theme.clone();
        let rows = gpui::list(self.list.clone(), move |row, window, cx| {
            this.update(cx, |this, cx| this.bubble(row, &colors, window, cx)).unwrap_or_else(|_| div().into_any_element())
        });
        let this = cx.entity().downgrade();
        let label = if theme.lang == Lang::Zh { "回到底部" } else { "Back to bottom" };
        let gap = if theme.lang == Lang::Zh { "回答不完整，等待同步" } else { "Incomplete reply, waiting for sync" };
        div().id(("chat", cx.entity_id())).role(Role::List).aria_label(self.name.clone())
            .aria_size_of_set(self.turns.len()).relative().size_full().min_w_0().ring(&theme)
            .track_focus(&self.focus.clone().tab_stop(lively(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) && let Some(key) = plain_key(event) {
                    this.key(key, cx);
                }
            }))
            .flex().flex_col()
            .child(div().relative().w_full().min_h_0().flex_1()
                .child(rows.size_full()).child(bar(&theme, &self.list, cx)).child(watch(self.list.clone(), cx.entity())))
            .when(self.missing, |made| made.child(Text::plain("gap", gap).paint(Tone::Warn).size(Size::S)))
            .when(self.away, |made| made.child(div().absolute().right(unit(12.0)).bottom(unit(4.0))
                .child(Button::new("bottom", label).size(Size::S).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| { this.bottom(); cx.notify(); });
                }))))
    }
}

#[cfg(test)]
mod tests;
