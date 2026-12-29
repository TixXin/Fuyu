use app_kit::{
    Opt, Size, Theme, Tone, select::Select,
    button::{Button, ButtonStyle},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div};

use super::FreshSettings;
use crate::{Word, row::say};

const LAYOUTS: [&str; 3] = ["settings-bar-layout-1", "settings-bar-layout-2", "settings-bar-layout-3"];

pub(in crate::fresh) type Layouts = [Option<Vec<app_shell_core::bar::items::Placement>>; 3];

pub(in crate::fresh) fn load_layouts(kept: &app_kernel::Preferences) -> Layouts {
    LAYOUTS.map(|key| kept.get(key).ok().flatten())
}

impl FreshSettings {
    fn items_head(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let stage = &self.stage;
        let board = &stage.board;
        let revision = stage.revision;
        let title = Word::BarItems.shared(lang);
        let is_usable = self.loaded && !stage.unreadable && !board.invalid;
        let mut head = div().w_full().min_w_0().min_h(theme.control_height(Size::M)).flex().flex_wrap().items_center().gap(theme.space(Size::S))
            .child(div().id("items-title").role(Role::Heading).aria_label(title.clone()).flex_none()
                .child(Text::plain("title", title).size(Size::L).bold(true)))
            .child(div().flex_1());
        if !is_usable || stage.busy || stage.island.is_none() {
            return head.into_any_element();
        }
        let missing = board.saved.iter().filter(|item| self.is_missing(item)).count();
        if missing > 0 {
            let this = cx.weak_entity();
            head = head.child(Button::new(("clear-missing", revision), Word::BarClearMissing.text(lang).replace("{}", &missing.to_string()))
                .icon("unplug").style(ButtonStyle::Ghost).size(Size::S)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.clear_missing(window, cx);
                        }
                    });
                }));
        }
        if !board.saved.is_empty() {
            let this = cx.weak_entity();
            head = head.child(Button::new(("reset-all", revision), Word::BarResetAll.shared(lang))
                .style(ButtonStyle::Ghost).size(Size::S)
                .confirm(Word::BarConfirmAll.shared(lang))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if revision == this.stage.revision {
                            this.reset_bar(window, cx);
                        }
                    });
                }));
        }
        head.into_any_element()
    }

    fn bar_tools(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let stage = &self.stage;
        let board = &stage.board;
        if board.items.is_empty() || stage.island.is_none() {
            return None;
        }
        let lang = theme.lang;
        let at = stage.layout_slot;
        let key = LAYOUTS[at];
        let saved = stage.saved_layouts[at].clone();
        let disabled = stage.busy || stage.drag.is_some() || stage.pending_edits > 0;
        let mut options = Vec::new();
        for item in &board.items {
            if board.is_idle(&item.id, &self.known.facts.bar) {
                continue;
            }
            let location = if self.is_missing(item) { Word::BarMissing } else if item.hidden { Word::BarNotOn }
                else if item.in_more { Word::BarInMore } else { super::board::heading(item.zone, stage.is_vertical()) };
            let source = board.source(item, stage.measured.as_ref(), &self.known.facts, lang);
            let hint = format!("{} · {source}", location.text(lang));
            options.push(Opt::new(item.id.clone(), board.title(&item.id, lang)).hint(hint));
        }
        let order = stage.order.clone();
        let label = say(("查找组件或来源", "Find item or source"), lang);
        let find = Select::new("bar-find", label.clone(), options).placeholder(label).search(true).disabled(disabled)
            .on_pick(move |id, window, cx| order.update(cx, |order, cx| order.pick(&id, window, cx)));
        let (choose, store, restore) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let slot = Button::new("slot", format!("{} {}", say(("方案", "Layout"), lang), at + 1)).size(Size::S)
            .icon("refresh-cw").disabled(disabled).on_press(move |_, cx| {
                let _ = choose.update(cx, |this, cx| {
                    this.stage.layout_slot = (at + 1) % LAYOUTS.len();
                    cx.notify();
                });
            });
        let save = Button::new("save-layout", say(("存为方案", "Save layout"), lang)).size(Size::S).disabled(disabled);
        let save = if saved.is_some() { save.confirm(say(("确认覆盖", "Overwrite"), lang)) } else { save };
        let save = save.on_press(move |window, cx| {
            let _ = store.update(cx, |this, cx| {
                if !this.current(cx) || this.stage.busy {
                    return;
                }
                let items = this.stage.board.items.clone();
                let stored = items.clone();
                let kept = this.kept.clone();
                this.stage.pending_edits += 1;
                this.save(move |_| kept.set(key, &items), move |this, result, _, cx| {
                    this.stage.pending_edits -= 1;
                    match result {
                        Ok(()) => this.stage.saved_layouts[at] = Some(stored),
                        Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                    }
                    cx.notify();
                }, window, cx);
                cx.notify();
            });
        });
        let apply = Button::new("apply-layout", say(("应用", "Apply"), lang)).size(Size::S).disabled(disabled || saved.is_none())
            .on_press(move |window, cx| {
                if let Some(items) = saved.clone() {
                    let _ = restore.update(cx, |this, cx| this.restore_layout(items, window, cx));
                }
            });
        let tools = div().w_full().flex().flex_wrap().gap(theme.space(Size::S)).items_center()
            .child(div().flex_1().min_w(app_kit::unit(160.0)).child(find)).child(slot).child(save).child(apply);
        let hint = say(("方向键选择，Alt + 方向键移动，回车打开菜单", "Use arrows to select, Alt + arrows to move, Enter for actions"), lang);
        Some(div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(tools)
            .child(Text::plain("bar-keys", hint).size(Size::S).paint(Tone::Dim).lines(2)).into_any_element())
    }

    pub(super) fn items_panel(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let stage = &self.stage;
        let board = &stage.board;
        let panel = div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::S)).child(self.items_head(theme, cx));
        if !self.loaded {
            return panel.child(Text::plain("reading", Word::BarReading.shared(lang)).paint(Tone::Dim)).into_any_element();
        }
        if stage.unreadable || board.invalid {
            return panel.child(Text::plain("unavailable", Word::BarUnavailable.shared(lang)).paint(Tone::Warn))
                .children((!board.invalid && !board.items.is_empty()).then(|| stage.order.clone())).into_any_element();
        }
        let hint = board.hint(stage.island.is_some())
            .map(|hint| Text::plain("hint", hint.shared(lang)).size(Size::S).paint(Tone::Dim));
        let detail = stage.detail.as_ref().and_then(|id| {
            let item = board.items.iter().find(|item| item.id == id.as_ref())?;
            let text = format!("{} · {} · {id}", board.title(id, lang), board.source(item, stage.measured.as_ref(), &self.known.facts, lang));
            let this = cx.weak_entity();
            Some(div().id("item-detail").role(Role::Status).aria_label(text.clone())
                .flex().items_start().gap(theme.space(Size::S))
                .child(div().min_w_0().flex_1().child(Text::plain("full-name", text).size(Size::S).selectable(true)))
                .child(Button::icon_only("hide-details", "x", Word::BarClose.shared(lang)).size(Size::S).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.stage.detail = None;
                        cx.notify();
                    });
                })))
        });
        let trouble = stage.feedback.as_ref()
            .filter(|status| matches!(status.word, Word::BarChanged | Word::BarConflict | Word::BarFailed))
            .map(|status| {
                let text = status.text(board, stage.is_vertical(), lang);
                let this = cx.weak_entity();
                let again = status.can_retry().then(|| {
                    Button::new("retry-bar", Word::RetrySetting.shared(lang)).size(Size::S).on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.retry_bar(window, cx));
                    })
                });
                div().id("bar-status").role(Role::Status).aria_label(text.clone())
                    .flex().items_center().gap(theme.space(Size::S))
                    .child(div().min_w_0().flex_1().child(Text::plain("feedback", text).size(Size::S).paint(Tone::Warn)))
                    .children(again)
            });
        panel.children(self.bar_tools(theme, cx)).children(hint).children(detail).children(trouble)
            .children((stage.island.is_some() || !board.items.is_empty()).then(|| stage.order.clone()))
            .children((!self.bare).then(|| div().w_full().pt(theme.space(Size::M)).child(self.form.clone())))
            .into_any_element()
    }
}
