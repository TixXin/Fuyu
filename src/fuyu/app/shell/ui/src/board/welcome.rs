use std::rc::Rc;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    icon::Icon,
    measuring, unit,
};
use gpui::{
    AnyElement, AvailableSpace, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, size,
};

use super::{Board, Word};
use crate::letters::lettered;

mod restore;
mod step;
pub(super) use restore::Restoration;
pub use step::Step;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Market,
    File,
    Plugins,
    Trouble,
    Guide,
    Tour,
    Preview,
    Choose,
    Profile(usize),
    Toggle(usize),
    Install,
    Skip,
    Empty,
    Retry,
    Stop,
    Details,
    Back,
    Read,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inventory {
    #[default]
    Loading,
    None,
    Disabled,
    Broken,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Installing,
    Offline,
    Missing,
    Failed,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Welcome {
    #[default]
    Starting,
    Failed,
    Safe,
    Storage,
    Idle,
    Hello,
    Tour { expanded: bool },
    Fresh { tour: Option<bool> },
    Choose {
        profiles: Vec<String>,
        choices: Vec<(String, Option<bool>)>,
    },
    Changes(Vec<String>),
    Pending {
        stage: Stage,
        names: Vec<String>,
        total: usize,
        details: bool,
    },
}

pub(super) struct Arrival {
    pub welcome: Welcome,
    pub inventory: Inventory,
    pub chosen: bool,
    send: Rc<dyn Fn(Action)>,
}

enum Greeting {
    Hidden,
    Alone,
    AboveBoard,
}

impl Greeting {
    fn shows_board(&self) -> bool {
        !matches!(self, Self::Alone)
    }
}

const MIN_BOARD: f64 = 80.0;

impl Board {
    pub(super) fn sync_above(&mut self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) {
        let reviewing = self.can_review() && self.restoration.as_ref().is_some_and(Restoration::visible);
        let next = if !reviewing
            && matches!(self.greeting(), Greeting::AboveBoard)
            && !self.step.as_ref().is_some_and(|_| self.shows_step())
            && let Some(here) = &self.arrival
        {
            let empty = self.layout.items.is_empty();
            let can_add = !self.kinds.is_empty();
            let wide = px(self.room.width as f32);
            let gap = f64::from(f32::from(theme.space(Size::S).to_pixels(window.rem_size())));
            let tall = measuring(window, cx, |window, cx| {
                let card = here.card(theme.lang, empty, can_add);
                let (_, mut body) = here.body(card, theme, None);
                let space = size(AvailableSpace::Definite(wide), AvailableSpace::MaxContent);
                f64::from(f32::from(body.layout_as_root(space, window, cx).height).ceil())
            });
            let used = tall + gap;
            if self.room.height - used >= MIN_BOARD {
                used
            } else {
                0.0
            }
        } else {
            0.0
        };
        if (next - self.above).abs() > 0.5 {
            let delta = self.above - next;
            self.above = next;
            if let Some(carry) = &mut self.hand.carry {
                self.origin.y -= px(delta as f32);
                carry.shift(0.0, delta);
                self.carry_on(cx);
            } else {
                self.settle(cx);
            }
        }
    }

    pub fn on_welcome(&mut self, send: impl Fn(Action) + 'static) {
        self.close_review();
        self.arrival = Some(Arrival {
            welcome: Welcome::Starting,
            inventory: Inventory::Loading,
            chosen: false,
            send: Rc::new(send),
        });
    }

    pub fn welcome(&mut self, welcome: Welcome, cx: &mut Context<Self>) {
        let changed = if let Some(here) = &mut self.arrival
            && here.welcome != welcome
        {
            here.welcome = welcome;
            true
        } else {
            false
        };
        if changed || (!self.shows_board() && !self.showing.is_empty()) {
            if changed {
                self.close_review();
            }
            if !self.shows_board() {
                self.hand.cancel_press();
            }
            self.settle(cx);
        }
    }

    pub fn inventory(&mut self, inventory: Inventory, chosen: bool, cx: &mut Context<Self>) {
        if let Some(here) = &mut self.arrival {
            here.inventory = inventory;
            here.chosen = chosen;
            if inventory == Inventory::Loading {
                self.close_review();
            }
            if !self.shows_board() {
                self.hand.cancel_press();
            }
            self.settle(cx);
        }
    }

    fn greeting(&self) -> Greeting {
        let Some(here) = &self.arrival else { return Greeting::Hidden };
        if self.is_editing {
            return Greeting::Hidden;
        }
        let occupied = !self.layout.items.is_empty();
        match (&here.welcome, here.inventory) {
            (_, Inventory::Loading) => Greeting::Alone,
            (Welcome::Safe, _) if occupied => Greeting::Hidden,
            (Welcome::Idle, Inventory::Active) if self.step.is_none() && (occupied || !self.kinds.is_empty()) => {
                Greeting::Hidden
            }
            (Welcome::Idle | Welcome::Changes(_) | Welcome::Pending { .. }, _) if occupied => {
                Greeting::AboveBoard
            }
            _ => Greeting::Alone,
        }
    }

    pub(super) fn shows_board(&self) -> bool {
        self.greeting().shows_board()
    }

    pub(super) fn can_adjust(&self) -> bool {
        !self.is_picture() && self.shows_board()
    }

    pub(super) fn greeted(&mut self, board: AnyElement, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let greeting = self.greeting();
        let together = greeting.shows_board();
        let room = (px(self.room.width as f32), px(self.room.height as f32));
        let reviewing = self.can_review() && self.restoration.as_ref().is_some_and(Restoration::visible);
        let fill = (!reviewing).then_some(room.1);
        let body = if matches!(greeting, Greeting::Hidden) {
            None
        } else if let Some(step) = self.step_card(theme, window, cx) {
            Some(step)
        } else {
            self.arrival.as_ref().map(|here| {
                let card = here.card(theme.lang, self.layout.items.is_empty(), !self.kinds.is_empty());
                here.body(card, theme, fill)
            })
        };
        if reviewing
            && let Some(review) = &mut self.restoration
        {
            return review.sheet(theme, room, body.map(|(_, body)| body), together.then_some(board));
        }
        let Some((title, body)) = body else { return board };
        lettered(theme)
            .id("first-open")
            .role(Role::Group)
            .aria_label(title)
            .w(room.0)
            .h(room.1)
            .map(|made| {
                if self.is_picture() || self.above > 0.0 {
                    made.overflow_hidden()
                } else {
                    made.overflow_y_scroll()
                }
            })
            .child(body)
            .children(together.then(|| div().mt(theme.space(Size::S)).child(board)))
            .into_any_element()
    }
}

impl Arrival {
    fn body(&self, card: Card, theme: &Theme, fill: Option<gpui::Pixels>) -> (SharedString, AnyElement) {
        let send = Rc::clone(&self.send);
        let centered = card.centered;
        let buttons = card.buttons.into_iter().map(|item| {
            let deliver = Rc::clone(&send);
            let style = if item.primary {
                ButtonStyle::Primary
            } else if centered {
                ButtonStyle::Ghost
            } else {
                ButtonStyle::Plain
            };
            let id = SharedString::from(format!("welcome-{:?}", item.action));
            let mut button = Button::new(id, item.label)
                .size(Size::S)
                .style(style)
                .disabled(item.disabled)
                .on_press(move |_, _| deliver(item.action));
            if item.action == Action::Stop {
                button = button.confirm(match theme.lang {
                    Lang::Zh => "确定停止？",
                    Lang::En => "Stop installing?",
                });
            }
            button
        });
        let title: SharedString = card.title.into();
        if centered {
            let badge = card.icon.map(|(name, tone)| {
                let (bg, border) = match tone {
                    Tone::Accent => (theme.colors.accent.opacity(0.14), theme.colors.accent.opacity(0.32)),
                    Tone::Danger => (theme.colors.danger.opacity(0.14), theme.colors.danger.opacity(0.32)),
                    _ => (theme.colors.hover, theme.colors.line),
                };
                div()
                    .size(unit(44.0))
                    .mb(theme.space(Size::Xs))
                    .rounded(theme.radius(Radius::Large))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(name).size(Size::L).paint(tone))
            });
            let body = div()
                .w_full()
                .when_some(fill, |made, height| made.min_h(height))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_center()
                .gap(theme.space(Size::S))
                .px(theme.space(Size::Xl))
                .py(unit(20.0))
                .children(badge)
                .child(div().max_w_full().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                .children(card.lines.into_iter().map(|text| {
                    div().max_w(unit(380.0)).text_color(theme.colors.dim).child(SharedString::from(text))
                }))
                .child(
                    div()
                        .mt(theme.space(Size::Xs))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap(theme.space(Size::Xs))
                        .children(buttons),
                );
            return (title, body.into_any_element());
        }
        let demo = card.demo.map(|expanded| {
            let mut preview = div()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .max_w(px(230.0))
                .px(theme.space(Size::M))
                .py(theme.space(Size::S))
                .rounded(theme.radius(Radius::Large))
                .bg(theme.colors.popup)
                .border_1()
                .border_color(theme.colors.line)
                .child(if theme.lang == Lang::Zh { "浮屿" } else { "Fuyu" });
            if expanded {
                preview = preview.child(if theme.lang == Lang::Zh { "首页   ·   组件   ·   设置" } else { "Home   ·   Widgets   ·   Settings" });
            }
            div().flex().justify_center().child(preview)
        });
        let body = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(theme.space(Size::S))
            .rounded(theme.radius(Radius::Large))
            .border_1()
            .border_color(theme.colors.line)
            .p(theme.space(Size::M))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
            .children(card.lines.into_iter().map(|text| {
                div().text_color(theme.colors.dim).child(SharedString::from(text))
            }))
            .children(demo)
            .child(div().flex().flex_wrap().gap(theme.space(Size::Xs)).children(buttons));
        (title, body.into_any_element())
    }
}

struct Item {
    label: String,
    action: Action,
    primary: bool,
    disabled: bool,
}

#[derive(Default)]
struct Card {
    title: String,
    lines: Vec<String>,
    buttons: Vec<Item>,
    centered: bool,
    icon: Option<(&'static str, Tone)>,
    demo: Option<bool>,
}

impl Card {
    fn button(&mut self, action: Action, label: impl Into<String>) {
        self.buttons.push(Item {
            label: label.into(),
            action,
            primary: self.buttons.is_empty(),
            disabled: false,
        });
    }
}

impl Arrival {
    fn card(&self, lang: Lang, empty: bool, can_add: bool) -> Card {
        let zh = lang == Lang::Zh;
        let text = |cn: &str, en: &str| if zh { cn.to_owned() } else { en.to_owned() };
        let mut card = Card::default();
        let trouble = text("查看原因", "Troubleshoot");
        let market = text("逛插件市场", "Browse plugins");
        let file = text("从文件安装", "Install from file");
        let back = text("返回", "Back");
        let guide = text("打开引导", "Open guide");
        let mut line = |cn: &str, en: &str| card.lines.push(text(cn, en));
        match &self.welcome {
            Welcome::Failed => {
                card.title = text("插件没能启动", "Plugins could not start");
                line("请到设置里查看原因。", "Check what happened in Settings.");
                card.button(Action::Trouble, trouble);
            }
            Welcome::Storage => {
                card.title = text("没能保存安装进度", "Could not save progress");
                line("已暂停下载。请检查数据文件夹。", "Downloads paused. Check the data folder.");
                card.button(Action::Retry, text("重试", "Retry"));
                card.button(Action::Trouble, trouble);
            }
            Welcome::Starting => card.title = text("正在启动浮屿", "Starting Fuyu"),
            _ if self.inventory == Inventory::Loading => {
                card.title = text("正在准备首页", "Getting Home ready");
            }
            Welcome::Safe => {
                card.title = text("浮屿在安全模式下运行", "Fuyu is in safe mode");
                line("自动安装已暂停。", "Automatic installs are paused.");
                card.button(Action::Trouble, trouble);
            }
            Welcome::Fresh { tour: None } => {
                card.title = text("欢迎使用浮屿", "Welcome to Fuyu");
                line("插件市场刚开张，插件会陆续上架。", "The plugin market has just opened. Plugins will arrive over time.");
                line("现在是早期版本，想要全部功能请先留着原来的浮屿。", "This is an early version. Keep the original Fuyu for everything it does today.");
                card.button(Action::Tour, text("看看用法", "Take a tour"));
                card.button(Action::Market, market);
                card.button(Action::File, file);
                card.button(Action::Empty, text("开始使用", "Get started"));
            }
            Welcome::Fresh { tour: Some(expanded) } => {
                card.title = text("试试展开和收起", "Try opening and closing");
                line("点收起条的空白处展开面板。悬停时可能先看到预览。", "Click a blank spot on the bar to open the panel. Hovering may show a preview first.");
                line("点右上角的 ∧ 收起。想再看，点托盘或菜单栏里的浮屿图标，选「引导」。", "Click ∧ at the top right to close. To return, click Fuyu in the tray or menu bar and choose Guide.");
                card.demo = Some(*expanded);
                card.button(Action::Preview, if *expanded { text("演示收起", "Preview closing") } else { text("演示展开", "Preview opening") });
                card.button(Action::Back, back);
                card.button(Action::Empty, text("开始使用", "Get started"));
            }
            Welcome::Hello => {
                card.title = text("欢迎使用浮屿", "Welcome to Fuyu");
                line("选几个插件开始。跳过会自动安装默认插件。", "Choose plugins to start. Skipping installs the defaults.");
                card.button(Action::Choose, text("选插件", "Choose plugins"));
                card.button(Action::Skip, text("跳过并装默认插件", "Skip and install defaults"));
                card.button(Action::Market, market);
                card.button(Action::File, file);
                card.button(Action::Empty, if self.inventory == Inventory::None {
                    text("先用空岛", "Start empty")
                } else {
                    text("关闭引导", "Close guide")
                });
                card.button(Action::Tour, text("看看用法", "Take a tour"));
            }
            Welcome::Tour { expanded } => {
                card.title = text("试试展开和收起", "Try opening and closing");
                line("点收起条的空白处展开面板。悬停时可能先看到预览。", "Click a blank spot on the bar to open the panel. Hovering may show a preview first.");
                line("点右上角的 ∧ 收起。想再看，点托盘或菜单栏里的浮屿图标，选「引导」。", "Click ∧ at the top right to close. To return, click Fuyu in the tray or menu bar and choose Guide.");
                card.demo = Some(*expanded);
                card.button(Action::Preview, if *expanded { text("演示收起", "Preview closing") } else { text("演示展开", "Preview opening") });
                card.button(Action::Back, back);
                card.button(Action::Choose, text("选插件", "Choose plugins"));
                card.button(Action::Skip, text("跳过并装默认插件", "Skip and install defaults"));
            }
            Welcome::Choose { choices, .. } if choices.iter().all(|(_, on)| on.is_none()) => {
                card.title = text("没有要补装的插件", "No more plugins to install");
                line("卸掉的插件可以在市场里重新安装。", "You can reinstall removed plugins from the market.");
                card.button(Action::Market, market);
                card.button(Action::Back, back);
            }
            Welcome::Choose { profiles, choices } => {
                card.title = text("想用浮屿做什么？", "What will you use Fuyu for?");
                line("选一种用法，再增减插件。", "Pick a group, then add or remove plugins.");
                let count = choices.iter().filter(|(_, picked)| *picked == Some(true)).count();
                card.button(Action::Install, if zh { format!("安装 {count} 个") } else { format!("Install {count}") });
                card.buttons[0].disabled = count == 0;
                card.button(Action::Back, back);
                card.button(Action::Market, market);
                for (i, name) in profiles.iter().enumerate() {
                    card.button(Action::Profile(i), name);
                }
                for (i, (name, on)) in choices.iter().enumerate() {
                    let Some(on) = on else { continue };
                    let label = if *on { format!("✓ {name}") } else { format!("+ {name}") };
                    card.button(Action::Toggle(i), label);
                }
            }
            Welcome::Changes(lines) => {
                card.title = text("这版有什么新变化", "What’s new");
                card.lines.clone_from(lines);
                card.button(Action::Read, text("知道了", "Got it"));
            }
            Welcome::Pending { stage, names, total, details } => {
                let left = names.len();
                card.title = if zh { format!("共 {total} 个插件，还差 {left} 个") } else { format!("{left} of {total} plugins left") };
                match stage {
                    Stage::Installing => line("正在安装，装好一个就能用一个。", "Installing. Use each plugin as it arrives."),
                    Stage::Offline => line("连不上市场。联网后会接着装。", "Market offline. Installs resume when you reconnect."),
                    Stage::Failed => line("有些插件没装好。可以重试或从文件装。", "Some installs failed. Retry or use a file."),
                    Stage::Missing => line("市场里暂时没有适用的版本。", "No compatible version is available yet."),
                    Stage::Unavailable => line("插件市场没能启动。", "The plugin market could not start."),
                }
                let shown = if *details { left } else { left.min(3) };
                card.lines.push(names[..shown].join(if zh { "、" } else { ", " }));
                if left > 3 {
                    card.button(Action::Details, if *details { text("收起名单", "Show less") } else { text("查看全部", "Show all") });
                }
                if *stage != Stage::Installing {
                    card.button(Action::Retry, text("重试", "Retry"));
                }
                card.button(Action::File, file);
                if *stage == Stage::Unavailable {
                    card.button(Action::Trouble, trouble);
                } else {
                    card.button(Action::Market, market);
                }
                card.button(Action::Stop, text("停止安装", "Stop installs"));
            }
            Welcome::Idle => {
                card.centered = empty;
                match self.inventory {
                    Inventory::Disabled => {
                        card.icon = Some(("power", Tone::Dim));
                        card.title = text("插件已全部停用", "All plugins are off");
                        line("重新开启需要的插件，首页小组件就会自动恢复。", "Turn plugins back on to restore your Home widgets.");
                        card.button(Action::Plugins, text("管理插件", "Manage plugins"));
                        card.button(Action::Market, market);
                    }
                    Inventory::Broken => {
                        card.icon = Some(("triangle-alert", Tone::Danger));
                        card.title = text("插件未能正常运行", "Plugins could not run");
                        line("到设置里看看出了什么问题，或去市场重新安装。", "Check what happened in Settings, or reinstall from the market.");
                        card.button(Action::Trouble, trouble);
                        card.button(Action::Market, market);
                    }
                    _ if self.chosen && empty && !can_add => {
                        card.icon = Some(("grid-2x2-plus", Tone::Dim));
                        card.title = Word::Cleared.text(lang).to_owned();
                        line("装上带小组件的插件后，就可以加到这里。", "Install a plugin with widgets to add them back here.");
                        card.button(Action::Market, market);
                    }
                    Inventory::None => {
                        card.icon = Some(("grid-2x2-plus", Tone::Accent));
                        card.title = text("给浮屿装几个插件", "Add plugins to Fuyu");
                        line("功能以插件形式按需安装。市场上架后就能装。", "Features come as plugins. Install them as they reach the market.");
                        line("现在还很早，原来的浮屿可以先留着一起用。", "It is still early. Keep the original Fuyu alongside for now.");
                        card.button(Action::Market, market);
                        if !self.chosen {
                            card.button(Action::Guide, guide);
                        }
                    }
                    Inventory::Active => {
                        card.icon = Some(("grid-2x2-plus", Tone::Accent));
                        card.title = text("给首页添点小组件", "Add widgets to Home");
                        line("当前已装插件不含首页卡片，去市场挑几个待办、日历或 AI 会话吧。", "Your installed plugins don't include Home cards yet. Pick Tasks, Calendar, or AI Sessions from the market.");
                        card.button(Action::Market, market);
                        if !self.chosen {
                            card.button(Action::Guide, guide);
                        }
                    }
                    Inventory::Loading => unreachable!(),
                }
            }
        }
        card
    }
}
