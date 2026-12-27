use std::rc::Rc;

use app_kit::{
    Lang, Opt, Size, Theme, Tone, button::Button,
    group_order::{GroupOrder, OrderEvent, OrderSpec},
    icon::Icon, list::Row, text::Text,
};
use gpui::{App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Window, div};

use super::{State, say, state};

fn row(id: &'static str, icon: &'static str, title: SharedString) -> Row {
    Row {
        lead: Some(Rc::new(move |_, _| Icon::new(icon).paint(Tone::Accent).into_any_element())),
        ..Row::new(id, title)
    }
}

fn sample(cx: &App) -> OrderSpec {
    let clock = say(cx, "时钟", "Clock");
    let mut spec = OrderSpec::new(say(cx, "组件顺序", "Widget order"))
        .group("left", say(cx, "左侧", "Left"), vec![
            row("rust-clock", "clock", clock.clone()),
            row("weather", "cloud-sun", say(cx, "天气", "Weather")),
            row("calendar", "calendar-days", say(cx, "日历", "Calendar")),
        ])
        .group("middle", say(cx, "中间", "Center"), vec![])
        .group("right", say(cx, "右侧", "Right"), vec![
            row("node-clock", "clock", clock),
            row("radio", "radio", "InternationalBroadcastingStationWithAnExtremelyLongName".into()),
        ]);
    spec.sources.insert("rust-clock".into(), say(cx, "Rust 插件", "Rust plugin"));
    spec.sources.insert("node-clock".into(), say(cx, "Node 插件", "Node plugin"));
    spec.locked.insert("calendar".into());
    spec
}

struct Demo {
    order: Entity<GroupOrder>,
    status: SharedString,
}

impl Demo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut spec = sample(cx);
        spec.actions = vec![
            Opt::new("auto", say(cx, "自动", "Automatic")),
            Opt::new("overflow", say(cx, "收进 +N", "Move to +N")),
            Opt::new("hide", say(cx, "不显示", "Hide")),
        ];
        let actions = spec.actions.clone();
        let demo = cx.weak_entity();
        let lang = Theme::of(cx).lang;
        spec.on_action = Some(Rc::new(move |(id, action), _, cx| {
            if let Some(item) = actions.iter().find(|item| item.id == action) {
                let _ = demo.update(cx, |this, cx| {
                    this.status = match lang {
                        Lang::Zh => format!("收到菜单操作 · {id} · {}", item.label),
                        Lang::En => format!("Menu action · {id} · {}", item.label),
                    }.into();
                    cx.notify();
                });
            }
        }));
        let order = cx.new(|cx| GroupOrder::new(spec, window, cx));
        cx.subscribe(&order, move |this, _, event: &OrderEvent, cx| {
            let (verb, placement) = match (lang, event) {
                (Lang::Zh, OrderEvent::Preview(p)) => ("预览", p),
                (Lang::En, OrderEvent::Preview(p)) => ("Preview", p),
                (Lang::Zh, OrderEvent::Cancel(p)) => ("已取消", p),
                (Lang::En, OrderEvent::Cancel(p)) => ("Canceled", p),
                (Lang::Zh, OrderEvent::Confirm(p)) => ("已移动", p),
                (Lang::En, OrderEvent::Confirm(p)) => ("Moved", p),
            };
            let group = match (lang, placement.group.as_ref()) {
                (Lang::Zh, "left") => "左侧",
                (Lang::Zh, "middle") => "中间",
                (Lang::Zh, _) => "右侧",
                (Lang::En, "middle") => "Center",
                (Lang::En, "left") => "Left",
                (Lang::En, _) => "Right",
            };
            let where_to = match (lang, &placement.before) {
                (Lang::Zh, Some(next)) => format!("{next} 之前"),
                (Lang::En, Some(next)) => format!("before {next}"),
                (Lang::Zh, None) => "末尾".into(),
                (Lang::En, None) => "end".into(),
            };
            this.status = format!("{verb} · {} → {group} · {where_to}", placement.id).into();
            cx.notify();
        }).detach();
        Self { order, status: SharedString::default() }
    }
}

impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let hint = say(cx, "Alt / Option + 方向键移动，Esc 取消拖动", "Alt / Option + arrows to move. Esc cancels a drag.");
        let text = if self.status.is_empty() { hint } else { self.status.clone() };
        div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::M))
            .child(self.order.clone())
            .child(Text::plain("status", text).size(Size::S).paint(Tone::Dim))
    }
}

pub fn states(window: &mut Window, cx: &mut App) -> Vec<State> {
    let demo = cx.new(|cx| Demo::new(window, cx));
    let mut disabled = sample(cx);
    disabled.disabled = true;
    let locked = cx.new(|cx| GroupOrder::new(disabled, window, cx));
    let empty = cx.new(|cx| {
        let mut spec = OrderSpec::new(say(cx, "组件顺序", "Widget order"));
        spec.empty_reason = say(cx, "还没添加组件", "No widgets added yet");
        let order = cx.weak_entity();
        spec.next = Some(Rc::new(move |_, cx| {
            let order = order.clone();
            let lang = Theme::of(cx).lang;
            Button::new("add", say(cx, "添加时钟", "Add clock")).icon("plus").on_press(move |window, cx| {
                let _ = order.update(cx, |this: &mut GroupOrder, cx| {
                    let (name, left, middle, right, clock) = match lang {
                        Lang::Zh => ("组件顺序", "左侧", "中间", "右侧", "时钟"),
                        Lang::En => ("Widget order", "Left", "Center", "Right", "Clock"),
                    };
                    let spec = OrderSpec::new(name).group("left", left, vec![])
                        .group("middle", middle, vec![row("rust-clock", "clock", clock.into())])
                        .group("right", right, vec![]);
                    this.respec(spec, window, cx);
                });
            }).into_any_element()
        }));
        GroupOrder::new(spec, window, cx)
    });
    vec![
        state("move between groups · Esc to cancel", move |_, _| demo.clone()),
        state("disabled", move |_, _| locked.clone()),
        state("empty · add a widget", move |_, _| empty.clone()),
    ]
}
