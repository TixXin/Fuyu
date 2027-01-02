use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use app_kit::{Assets, Lang, Spec, Theme, install};
use app_shell_core::taskbar::{State, Target};
use app_shell_ui::taskbar::{Strip, StripHost, StripSpec};
use gpui::{
    AnyElement, App, AppContext, Application, FontWeight, IntoElement, ParentElement, Styled,
    Window, div,
};

const LINES: [(&str, &str); 4] = [
    ("海面上的风慢慢停了", "The wind on the sea has gone still"),
    ("我们把灯留到天亮", "We leave the lamp on until dawn"),
    ("远处有人还在唱着歌", "Far away someone is still singing"),
    ("今晚的月亮很近", "The moon is close tonight"),
];
const WIDTH: f64 = 260.0;
const LINE: Duration = Duration::from_secs(3);

struct Lyrics {
    at: Rc<Cell<usize>>,
    told: RefCell<Vec<State>>,
}

impl StripHost for Lyrics {
    fn content(&self, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let (now, next) = LINES[self.at.get() % LINES.len()];
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_end()
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(now),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_color(theme.colors.dim)
                    .child(next),
            )
            .into_any_element()
    }

    fn told(&self, state: State, _: &mut App) {
        println!("{state:?}");
        self.told.borrow_mut().push(state);
    }
}

fn main() {
    let seconds = std::env::args()
        .nth(1)
        .and_then(|word| word.parse::<u64>().ok())
        .unwrap_or(20);
    Application::with_platform(gpui_platform::current_platform(false))
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            install(
                Theme::new(&Spec {
                    lang: Lang::Zh,
                    ..Spec::default()
                }),
                cx,
            );
            let at = Rc::new(Cell::new(0));
            let host = Rc::new(Lyrics {
                at: Rc::clone(&at),
                told: RefCell::default(),
            });
            let spec = StripSpec {
                name: "歌词".into(),
                width: WIDTH,
                target: Target::Primary,
            };
            let strip = cx.new(|cx| Strip::new(spec, host, cx));
            cx.spawn(async move |cx| {
                for turn in 0..seconds.div_ceil(LINE.as_secs()) {
                    at.set(turn as usize);
                    strip.update(cx, |strip, cx| strip.redraw(cx));
                    cx.background_executor().timer(LINE).await;
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}
