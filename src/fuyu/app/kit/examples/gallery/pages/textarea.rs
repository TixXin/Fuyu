use app_kit::{Size, button::{Button, ButtonStyle}, input::SendWhen, textarea::{Textarea, TextareaSpec}};
use gpui::{App, AppContext, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{State, image::serve, say, state};

fn live(name: &'static str, spec: TextareaSpec, pictures: Vec<SharedString>, window: &mut Window, cx: &mut App) -> State {
    let area = cx.new(|cx| {
        let mut area = Textarea::new(spec, window, cx);
        area.set_pictures(pictures, cx);
        area
    });
    state(name, move |_, _| area.clone())
}

pub fn states(window: &mut Window, cx: &mut App) -> Vec<State> {
    serve(cx);
    let name = say(cx, "回复", "Reply");
    let placeholder = say(cx, "写点什么，Shift+回车换行", "Write something, Shift+Enter breaks the line");
    let long = say(cx, "第一段很长，会自己换行，一直写到放不下为止，然后开始滚。\n\n第二段\n第三段\n第四段\n第五段", "The first paragraph is long and wraps by itself until there is no more room.\n\nSecond\nThird\nFourth\nFifth");
    let send = app_kit::input::draw(|_, cx| div().flex().justify_end().child(Button::new("send", say(cx, "发送", "Send")).size(Size::S).style(ButtonStyle::Primary)).into_any_element());
    let of = TextareaSpec { name, placeholder, send: SendWhen::Enter, ..TextareaSpec::default() };
    vec![
        live("empty", of.clone(), vec![], window, cx),
        live("grown, four lines at most", TextareaSpec { value: long, most: 4, ..of.clone() }, vec![], window, cx),
        live("pictures and a button", TextareaSpec { value: say(cx, "这两张图哪张好？", "Which of these two is better?"), pictures: 4, fewest: 1, after: Some(send), ..of.clone() }, vec!["shot".into(), "gone".into()], window, cx),
        live("off", TextareaSpec { disabled: true, ..of }, vec![], window, cx),
    ]
}
