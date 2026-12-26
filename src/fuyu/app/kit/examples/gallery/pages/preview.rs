use std::rc::Rc;

use app_kit::{Lang, Look, Size, Spec, Theme, Tone, button::Button, contrast, icon::Icon, preview::Preview, text::Text, toggle::Toggle};
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

fn panel(cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    let (title, hint, go) = (say(cx, "番茄钟到点了", "Time is up"), say(cx, "专注 25 分钟，歇一会儿", "25 minutes of focus, take a break"), say(cx, "再来一轮", "Once more"));
    let bar = div().w_full().flex().items_center().gap(theme.space(Size::S)).child(Icon::new("timer").paint(Tone::Accent)).child(Text::plain("title", title).bold(true)).child(div().flex_1()).child(Toggle::new("on", "", true).bare());
    div()
        .size_full()
        .p(theme.space(Size::L))
        .flex()
        .flex_col()
        .justify_between()
        .bg(theme.colors.card)
        .child(bar)
        .child(div().flex().items_center().justify_between().child(Text::plain("hint", hint).paint(Tone::Dim)).child(Button::new("go", go)))
        .into_any_element()
}

pub fn states(_: &mut Window, cx: &mut App) -> Vec<State> {
    let name = say(cx, "提醒的样子", "How a reminder looks");
    let other = name.clone();
    let theme = Theme::of(cx);
    let turned = Rc::new(Theme::new(&Spec { look: if contrast(theme.colors.text, gpui::black()) > 4.0 { Look::Light } else { Look::Dark }, lang: if theme.lang == Lang::Zh { Lang::En } else { Lang::Zh }, ..Spec::default() }));
    vec![
        state("as big as it fits", move |_, _| Preview::new("whole", name.clone(), (560.0, 130.0), |_, cx| panel(cx))),
        state("half size, another theme", move |_, _| div().max_w(px(280.0)).child(Preview::new("half", other.clone(), (560.0, 130.0), |_, cx| panel(cx)).theme(Rc::clone(&turned)))),
    ]
}
