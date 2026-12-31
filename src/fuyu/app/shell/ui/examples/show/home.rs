use app_kit::Lang;
use app_shell_core::board::{
    layout::Layout,
    size::WidgetSize::{L, M, S, W},
};
use app_shell_ui::{
    HeaderEntry, PageEntry, Standing,
    board::{
        Board,
        welcome::{Inventory, Welcome},
    },
};
use gpui::{
    AnyElement, App, AppContext, Entity, Focusable, IntoElement, ParentElement, Pixels, Size, Styled,
    Window, div,
};

use crate::{fake::Fake, samples};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Empty,
    First,
    Narrow,
    Last,
    Edit,
}

pub struct Glance(Entity<Board>);

impl Glance {
    pub fn new(lang: Lang, edit: bool, window: &mut Window, cx: &mut App) -> Self {
        let samples = samples::Fake::new(lang);
        let mut layout = Layout::default();
        for (widget, size) in [("weather", M), ("battery", S), ("away", S), ("todos", M), ("music", M)] {
            layout.add("sample", widget, size);
        }
        Self(cx.new(|cx| {
            let mut board = Board::new(samples.clone(), layout, window, cx);
            board.for_glance();
            board.set_kinds(samples.kinds(), cx);
            board.edit(edit, cx);
            board
        }))
    }

    pub fn page(&self, page: usize, room: Size<f32>, cx: &mut App) -> AnyElement {
        self.0.update(cx, |board, cx| {
            board.set_room(room, cx);
            board.turn_to(page, cx);
        });
        div().w(gpui::px(room.width)).h(gpui::px(room.height)).child(self.0.clone()).into_any_element()
    }

    pub fn editor(&self, size: Size<Pixels>, cx: &mut App) -> AnyElement {
        let room = gpui::size(432.0, 104.0 + app_shell_ui::board::EDIT_TOOLS);
        self.0.update(cx, |board, cx| board.set_room(room, cx));
        div().w(size.width).h(size.height).flex().items_center().justify_center().child(self.0.clone()).into_any_element()
    }

    pub fn pages(&self, room: Size<f32>, cx: &mut App) -> usize {
        self.0.update(cx, |board, cx| {
            board.set_room(room, cx);
            board.pages()
        })
    }
}

pub struct Home {
    board: Entity<Board>,
    view: View,
}

fn packed() -> Layout {
    let mut layout = samples::usual();
    for _ in 0..3 {
        for (widget, size) in [
            ("music", W),
            ("weather", M),
            ("today", L),
            ("away", S),
            ("battery", S),
            ("todos", M),
            ("network", M),
        ] {
            layout.add("sample", widget, size);
        }
    }
    layout
}

impl Home {
    pub fn new(lang: Lang, view: View, window: &mut Window, cx: &mut App) -> Self {
        let samples = samples::Fake::new(lang);
        let board = cx.new(|cx| {
            let mut board = Board::new(samples.clone(), Layout::default(), window, cx);
            board.on_welcome(|_| {});
            board.welcome(Welcome::Idle, cx);
            if view == View::Empty {
                board.set_kinds(Vec::new(), cx);
                board.inventory(Inventory::None, false, cx);
            } else {
                let mut kinds = samples.kinds();
                for kind in &mut kinds {
                    if kind.widget == "weather" {
                        kind.title = match lang {
                            Lang::Zh => "天气预报 · 海边观测站未来两个星期的降雨概率和风向",
                            Lang::En => "Weather forecast · Coastal station rainfall and wind for the next fortnight",
                        }.into();
                        kind.standing = Standing::Stuck;
                    }
                }
                board.set_kinds(kinds, cx);
                board.inventory(Inventory::Active, true, cx);
                board.set_layout(packed(), cx);
                board.edit(view == View::Edit, cx);
            }
            board
        });
        Self { board, view }
    }

    pub fn page(&self, size: Size<Pixels>, cx: &mut App) -> AnyElement {
        self.board.update(cx, |board, cx| {
            board.set_room(size.map(f32::from), cx);
            if self.view == View::Last {
                board.turn_to(board.pages() - 1, cx);
            }
        });
        div()
            .w(size.width)
            .h(size.height)
            .child(self.board.clone())
            .into_any_element()
    }

    pub fn report(&self, cx: &App) {
        let board = self.board.read(cx);
        println!(
            "Board {}/{}  widgets={}  edit={}",
            board.page() + 1,
            board.pages(),
            board.layout().items.len(),
            board.is_editing()
        );
    }

    pub fn edit_button(&self, cx: &App) -> AnyElement {
        let board = self.board.downgrade();
        let press = move |window: &mut Window, cx: &mut App| {
            drop(board.update(cx, |board, cx| {
                if board.focus_handle(cx).is_rendered(window) {
                    board.edit(!board.is_editing(), cx);
                }
            }));
        };
        Board::adjust_button("adjust", Some(&self.board), false, press, cx)
    }

    pub fn finish_editing(&self, cx: &mut App) -> bool {
        if !self.board.read(cx).is_editing() {
            return false;
        }
        self.board.update(cx, |board, cx| board.edit(false, cx));
        true
    }
}

pub fn entry(fake: &Fake) -> PageEntry {
    PageEntry {
        key: "fuyu#home".into(),
        plugin: Default::default(),
        title: fake.say("首页", "Home").into(),
        icon: "house".into(),
        rank: Some(i32::MIN),
        height: None,
        takes_files: false,
        standing: Standing::Ready,
    }
}

pub fn adjust() -> HeaderEntry {
    HeaderEntry {
        key: "home/adjust".into(),
        plugin: Default::default(),
        pages: vec!["fuyu#home".into()],
    }
}
