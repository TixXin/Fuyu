use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use app_kit::{
    Lang, Size, Theme,
    input::{Input, InputSpec},
    list::{List, ListEvent, ListSpec, Row, Ways},
};
use app_shell_core::popup::Anchor;
use app_shell_ui::{Popup, PopupDeed, PopupHost, PopupSpec, Stays};
use gpui::{
    AnyElement, App, AppContext, AsyncApp, Entity, Focusable, IntoElement, ParentElement, QuitMode,
    Styled, Window, div, px, size,
};

use crate::{Done, shoot};

const TURNS: u32 = 4;
const OPEN_FOR: Duration = Duration::from_secs(15);
const SHUT_FOR: Duration = Duration::from_secs(4);

struct Clips {
    lang: Lang,
    search: RefCell<Option<Entity<Input>>>,
    list: Entity<List>,
}

impl Clips {
    fn search(&self, window: &mut Window, cx: &mut App) -> Entity<Input> {
        let made = || {
            cx.new(|cx| {
                let say = if self.lang == Lang::Zh {
                    "搜索剪贴记录"
                } else {
                    "Search clips"
                };
                let spec = InputSpec {
                    name: say.into(),
                    placeholder: say.into(),
                    ..InputSpec::default()
                };
                Input::new(spec, window, cx)
            })
        };
        self.search.borrow_mut().get_or_insert_with(made).clone()
    }
}

impl PopupHost for Clips {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(theme.space(Size::S))
            .px(theme.space(Size::S))
            .pb(theme.space(Size::S))
            .child(self.search(window, cx))
            .child(div().flex_1().min_h(px(0.0)).child(self.list.clone()))
            .into_any_element()
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        println!("{deed:?}");
        if deed == PopupDeed::Seen(true) {
            window.focus(&self.list.focus_handle(cx), cx);
        }
    }
}

fn rows(lang: Lang) -> Vec<Row> {
    let zh = [
        "明天下午三点开会，记得带上设计稿",
        "https://github.com/zed-industries/zed",
        "cargo test --workspace --all-targets",
        "上海市徐汇区漕溪北路 88 号",
        "这一条很长，要看它在窄窗口里会不会把旁边的字挤走，或者自己折成两行",
    ];
    let en = [
        "Meeting at 3 pm tomorrow, bring the design",
        "https://github.com/zed-industries/zed",
        "cargo test --workspace --all-targets",
        "88 North Caoxi Road, Xuhui District, Shanghai",
        "This one is long, to see whether it pushes what is beside it away in a narrow window",
    ];
    let texts = if lang == Lang::Zh { zh } else { en };
    (0..20)
        .map(|at| Row {
            presses: true,
            ..Row::new(format!("clip-{at}"), texts[at % texts.len()])
        })
        .collect()
}

fn made(lang: Lang, cx: &mut App) -> (Entity<Popup>, Entity<List>) {
    let say = |zh: &'static str, en| if lang == Lang::Zh { zh } else { en };
    let list = cx.new(|cx| {
        let rows = rows(lang);
        let spec = ListSpec {
            name: say("剪贴记录", "Clips").into(),
            total: rows.len(),
            ..ListSpec::default()
        };
        let mut list = List::new(spec, cx);
        let digits = Ways {
            digits: Some(0),
            ..Ways::default()
        };
        list.set_ways(digits, cx);
        list.put_rows(0, rows, cx);
        list
    });
    let host = Rc::new(Clips {
        lang,
        search: RefCell::default(),
        list: list.clone(),
    });
    let spec = PopupSpec {
        stays: Stays::default(),
        name: say("剪贴板", "Clipboard").into(),
        size: size(380.0, 559.0),
        anchor: Anchor::Pointer,
        pinned: None,
        keep: None,
    };
    (cx.new(|cx| Popup::new(spec, host, cx)), list)
}

pub async fn open(lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    let (popup, list) = cx.update(|cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        made(lang, cx)
    });
    let shuts = popup.clone();
    let _picked = cx.update(|cx| {
        cx.subscribe(&list, move |_, event: &ListEvent, cx| {
            println!("{event:?}");
            if matches!(event, ListEvent::Press { .. }) {
                shuts.update(cx, |popup, cx| popup.leave(cx).detach());
            }
        })
    });
    for _ in 0..TURNS {
        popup.update(cx, Popup::open);
        cx.background_executor().timer(OPEN_FOR).await;
        popup.update(cx, Popup::close);
        cx.background_executor().timer(SHUT_FOR).await;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

pub async fn shoot(folder: &Path, lang: Lang, name: &str, cx: &mut AsyncApp) -> Done<()> {
    let before = cx.update(|cx| cx.windows());
    let (popup, _list) = cx.update(|cx| made(lang, cx));
    popup.update(cx, Popup::warm);
    let rest = cx.update(|cx| Theme::of(cx).motion.slow);
    cx.background_executor().timer(rest).await;
    let window = cx.update(|cx| {
        cx.windows()
            .into_iter()
            .find(|window| !before.contains(window))
    });
    let window = window.ok_or("the pop-up window did not open")?;
    let picture = cx.update(|cx| {
        cx.update_window(window, |_, window, cx| {
            for _ in 0..3 {
                window.refresh();
                window.draw(cx).clear(cx);
            }
            window.render_to_image()
        })
    })??;
    shoot::save(picture, &folder.join(format!("{name}-popup.png")))
}
