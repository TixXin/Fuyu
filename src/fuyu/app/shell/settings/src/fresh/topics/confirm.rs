use std::sync::Arc;

use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    form::Value,
    popover::Popover,
    text::Text,
};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::super::{FreshSettings, general::SHOW};
use crate::{deputy, desktop, phones, spec::text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::fresh) enum ConfirmAction {
    HideLastEntry { island: bool },
    RemoveDesktopCopies { key: SharedString, title: SharedString, count: usize },
    AllowDeputy { plugin: String, title: SharedString, detail: SharedString },
    AllowPhone { public: String, title: SharedString, detail: SharedString },
}

impl ConfirmAction {
    fn copy(&self, lang: Lang) -> (SharedString, SharedString, SharedString) {
        match self {
            Self::HideLastEntry { island: true } => (
                text(lang, "隐藏最后一个入口？", "Hide the last entry point?"),
                text(
                    lang,
                    if cfg!(target_os = "macos") {
                        "菜单栏图标已经隐藏。再隐藏浮屿岛后，桌面上将没有任何入口。之后再次打开浮屿会回到通用页的「显示浮屿」开关。"
                    } else {
                        "托盘图标已经隐藏。再隐藏浮屿岛后，桌面上将没有任何入口。之后再次打开浮屿会回到通用页的「显示浮屿」开关。"
                    },
                    if cfg!(target_os = "macos") {
                        "The menu bar icon is already hidden. Hiding the island leaves no visible entry point. Opening Fuyu again brings you back to Show Fuyu in General."
                    } else {
                        "The tray icon is already hidden. Hiding the island leaves no visible entry point. Opening Fuyu again brings you back to Show Fuyu in General."
                    },
                ),
                text(lang, "仍要隐藏", "Hide anyway"),
            ),
            Self::HideLastEntry { island: false } => (
                text(lang, "隐藏最后一个入口？", "Hide the last entry point?"),
                text(
                    lang,
                    if cfg!(target_os = "macos") {
                        "浮屿岛已经隐藏。再隐藏菜单栏图标后，桌面上将没有任何入口。之后再次打开浮屿会回到通用页的「显示浮屿」开关。"
                    } else {
                        "浮屿岛已经隐藏。再隐藏托盘图标后，桌面上将没有任何入口。之后再次打开浮屿会回到通用页的「显示浮屿」开关。"
                    },
                    if cfg!(target_os = "macos") {
                        "The island is already hidden. Hiding the menu bar icon leaves no visible entry point. Opening Fuyu again brings you back to Show Fuyu in General."
                    } else {
                        "The island is already hidden. Hiding the tray icon leaves no visible entry point. Opening Fuyu again brings you back to Show Fuyu in General."
                    },
                ),
                text(lang, "仍要隐藏", "Hide anyway"),
            ),
            Self::RemoveDesktopCopies { title, count, .. } => (
                match lang {
                    Lang::Zh => format!("移除全部 {count} 份「{title}」？").into(),
                    Lang::En => format!("Remove all {count} copies of {title}?").into(),
                },
                text(
                    lang,
                    "关掉开关会一次性拿走桌面上同一种组件的全部副本。如果只想删其中一份，可以在下方列表单独移除。",
                    "Turning this switch off removes every copy of this widget from the desktop. To delete only one, use the single-copy button below.",
                ),
                text(lang, "全部移除", "Remove all"),
            ),
            Self::AllowDeputy { title, detail, .. } => (
                match lang {
                    Lang::Zh => format!("允许「{title}」替你点「允许」？").into(),
                    Lang::En => format!("Let {title} press Allow for you?").into(),
                },
                match lang {
                    Lang::Zh => format!("该插件（{detail}）将可以自动替你批准 AI 审批请求，请确认你信任它。每次代答都会留记录，随时可以一键关闭。").into(),
                    Lang::En => format!("This plugin ({detail}) will be able to approve AI prompts on your behalf. Only enable it if you trust it. Every approval is logged and you can turn it off in one press.").into(),
                },
                text(lang, "确认授权", "Allow"),
            ),
            Self::AllowPhone { title, detail, .. } => (
                match lang {
                    Lang::Zh => format!("允许手机「{title}」替你点「允许」？").into(),
                    Lang::En => format!("Let phone {title} press Allow for you?").into(),
                },
                match lang {
                    Lang::Zh => format!("设备信息：{detail}。授权后这台手机可以远程批准 AI 审批请求，每次都会留记录，随时可以关闭。").into(),
                    Lang::En => format!("Device: {detail}. This phone will be able to approve AI prompts remotely. Every approval is logged and you can turn it off anytime.").into(),
                },
                text(lang, "确认授权", "Allow"),
            ),
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn ask_confirm(&mut self, action: ConfirmAction, window: &mut Window, cx: &mut Context<Self>) {
        self.topics.confirm = Some(action);
        self.fill(window, cx);
        cx.notify();
    }

    pub(in crate::fresh) fn run_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.topics.confirm.take() else { return };
        match action {
            ConfirmAction::HideLastEntry { island: true } => self.apply_hide_island(window, cx),
            ConfirmAction::HideLastEntry { island: false } => {
                let lang = Theme::of(cx).lang;
                let key: SharedString = "tray/visible".into();
                let title = self.topic_sections(lang).into_iter().flat_map(|section| section.fields).find(|field| field.key == key).map_or_else(|| key.clone(), |field| field.title);
                if let Some(write) = self.written(&key, &Value::Flag(false)) {
                    self.tell(write, window, cx);
                    self.remember(key, title, Some(super::super::before::Before::Value(Value::Flag(true))), cx);
                }
            }
            ConfirmAction::RemoveDesktopCopies { key, title, .. } => {
                let whole = self.before(&key, Some(Value::Flag(true)));
                if let Some(write) = self.written(&key, &Value::Flag(false)) {
                    self.tell(write, window, cx);
                    self.reload(cx);
                    self.remember(key, title, whole, cx);
                }
            }
            ConfirmAction::AllowDeputy { plugin, title, .. } => {
                let prev = self.known.facts.deputy.chosen.clone().unwrap_or_default();
                self.choose_deputy(Some(plugin), window, cx);
                self.remember(deputy::KEY.into(), title, Some(super::super::before::Before::Value(Value::Text(prev.into()))), cx);
            }
            ConfirmAction::AllowPhone { public, title, .. } => {
                let key: SharedString = format!("{}{public}", phones::PREFIX).into();
                let target = public.clone();
                if let Some(phone) = Arc::make_mut(&mut self.known.facts).phones.iter_mut().find(|phone| phone.public == target) {
                    phone.may_allow = true;
                }
                self.tell(move |source| source.let_phone_allow(&target, true).map(|()| None), window, cx);
                self.remember(key, title, Some(super::super::before::Before::Value(Value::Flag(false))), cx);
            }
        }
        self.fill(window, cx);
        cx.notify();
    }

    pub(in crate::fresh) fn confirm_dialog(&self, theme: &Theme, cx: &Context<Self>) -> Popover {
        let lang = theme.lang;
        let open = self.topics.confirm.is_some();
        let (title, body, ok_label) = self.topics.confirm.as_ref()
            .map(|action| action.copy(lang))
            .unwrap_or_default();
        let view = cx.weak_entity();
        let dismiss = view.clone();
        Popover::middle("topic-confirm-dialog", open, move |_, cx| {
            let theme = Theme::of(cx);
            let cancel_view = view.clone();
            let confirm_view = view.clone();
            let cancel = Button::new("cancel-topic-confirm", text(lang, "取消", "Cancel"))
                .on_press(move |_, cx| {
                    let _ = cancel_view.update(cx, |this, cx| {
                        this.topics.confirm = None;
                        cx.notify();
                    });
                });
            let ok = Button::new("ok-topic-confirm", ok_label.clone())
                .style(ButtonStyle::Primary)
                .tone(Tone::Danger)
                .on_press(move |window, cx| {
                    let _ = confirm_view.update(cx, |this, cx| this.run_confirm(window, cx));
                });
            div()
                .flex()
                .flex_col()
                .gap(theme.space(Size::L))
                .child(Text::plain("confirm-title", title.clone()).size(Size::L).bold(true))
                .child(Text::plain("confirm-body", body.clone()).size(Size::S).paint(Tone::Dim).lines(4))
                .child(div().flex().flex_wrap().justify_end().gap(theme.space(Size::S)).child(cancel).child(ok))
                .into_any_element()
        })
        .name(
            self.topics.confirm.as_ref()
                .map(|action| action.copy(lang).0)
                .unwrap_or_default(),
        )
        .own_shortcuts()
        .on_open(move |open, _, cx| {
            if !open {
                let _ = dismiss.update(cx, |this, cx| {
                    this.topics.confirm = None;
                    cx.notify();
                });
            }
        })
    }

    pub(in crate::fresh) fn intercept_confirm(
        &mut self,
        key: &str,
        value: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let lang = Theme::of(cx).lang;
        if key == SHOW && *value == Value::Flag(false) && !self.known.tray.visible {
            self.ask_confirm(ConfirmAction::HideLastEntry { island: true }, window, cx);
            return true;
        }
        if key == "tray/visible" && *value == Value::Flag(false) && self.known.island_off {
            self.ask_confirm(ConfirmAction::HideLastEntry { island: false }, window, cx);
            return true;
        }
        if desktop::is_card(key) && *value == Value::Flag(false) {
            let count = desktop::copies_of(&self.known.desktop, key);
            if count > 1 {
                let title = self.known.facts.widgets.iter()
                    .find(|offer| desktop::card_key(&offer.key) == key)
                    .map_or_else(|| SharedString::from(key.to_owned()), |offer| offer.name(lang));
                self.ask_confirm(ConfirmAction::RemoveDesktopCopies { key: key.to_owned().into(), title, count }, window, cx);
                return true;
            }
        }
        if key == deputy::KEY && let Value::Text(chosen) = value && !chosen.is_empty()
            && self.known.facts.deputy.chosen.as_deref() != Some(chosen.as_ref())
        {
            let title = self.known.facts.deputy.able.iter()
                .find(|(id, _)| id == chosen.as_ref())
                .map_or_else(|| chosen.clone(), |(_, words)| match lang { Lang::Zh => words.zh.clone().into(), Lang::En => words.en.clone().into() });
            let origin = self.known.facts.card(chosen.as_ref()).map_or_else(
                || chosen.to_string(),
                |card| {
                    let kind = if card.official { text(lang, "官方", "official") } else { text(lang, "第三方", "third-party") };
                    format!("{kind} · {}", card.plugin)
                },
            );
            self.ask_confirm(ConfirmAction::AllowDeputy { plugin: chosen.to_string(), title, detail: origin.into() }, window, cx);
            return true;
        }
        if let Some(public) = key.strip_prefix(phones::PREFIX) && *value == Value::Flag(true)
            && let Some(phone) = self.known.facts.phones.iter().find(|phone| phone.public == public)
            && !phone.may_allow
        {
            let detail = format!("{} · {}", phone.fingerprint, phone.since);
            self.ask_confirm(ConfirmAction::AllowPhone { public: public.to_owned(), title: phone.name.clone().into(), detail: detail.into() }, window, cx);
            return true;
        }
        false
    }
}
