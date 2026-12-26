use std::rc::Rc;

use app_kit::{Lang, Look, Opt, Size, Skin, Spec, Theme, Tone, choice::Choice, list::{List, ListEvent, ListSpec, Row}, slider::Slider, stack::Stack, stage, text::Text, toggle::Toggle, unit};
use gpui::{AppContext, AsyncApp, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div, px, size};

use crate::{Done, pages::{ALL, State}, shoot::Drawn};

struct Browse {
    spec: Spec,
    page: usize,
    width: f64,
    states: Vec<State>,
    names: Entity<List>,
}

pub async fn open(wanted: Option<&str>, contrast: bool, cx: &mut AsyncApp) -> Done<()> {
    let page = wanted.and_then(|word| ALL.iter().position(|page| page.name == word)).unwrap_or(0);
    let bounds = cx.update(|cx| Bounds::centered(None, size(px(880.0), px(720.0)), cx));
    let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..WindowOptions::default() };
    let opening = cx.update(|cx| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
        cx.open_window(options, move |window, cx| {
            window.set_window_title("Fuyu kit");
            cx.new(|cx| Browse::new(page, contrast, window, cx))
        })
    });
    opening.await?;
    Ok(())
}

impl Browse {
    fn new(page: usize, contrast: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let names = cx.new(|cx| {
            let mut list = List::new(ListSpec { name: "Components".into(), total: ALL.len(), picks: true, ..ListSpec::default() }, cx);
            list.put_rows(0, ALL.iter().map(|page| Row::new(page.name, page.name)).collect(), cx);
            list.pick(Some(ALL[page].name.into()), cx);
            list
        });
        cx.subscribe_in(&names, window, |this, _, event: &ListEvent, window, cx| {
            if let ListEvent::Pick { at, .. } = event {
                this.page = *at;
                this.rebuild(window, cx);
            }
        })
        .detach();
        let mut made = Self { spec: Spec { contrast, ..Spec::default() }, page, width: 380.0, states: Vec::new(), names };
        made.rebuild(window, cx);
        made
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Theme::new(&self.spec).install(cx);
        self.states = (ALL[self.page].states)(window, cx);
        cx.notify();
    }

    fn pair(id: &'static str, name: &'static str, options: [(&'static str, &'static str); 2], second: bool, cx: &mut Context<Self>, set: fn(&mut Spec, bool)) -> Choice {
        let this = cx.entity().downgrade();
        let last = SharedString::from(options[1].0);
        Choice::new(id, name, options.map(|(id, label)| Opt::new(id, label))).picked([options[usize::from(second)].0]).on_pick(move |picks, window, cx| {
            let _ = this.update(cx, |this, cx| {
                set(&mut this.spec, picks.first() == Some(&last));
                this.rebuild(window, cx);
            });
        })
    }
}

impl Render for Browse {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let spec = self.spec.clone();
        let (wide, large, strong) = (cx.entity().downgrade(), cx.entity().downgrade(), cx.entity().downgrade());
        let controls = Stack::new("controls")
            .across()
            .wrap(true)
            .child(div().child(Self::pair("look", "Look", [("dark", "Dark"), ("light", "Light")], spec.look == Look::Light, cx, |spec, on| spec.look = if on { Look::Light } else { Look::Dark })))
            .child(div().child(Self::pair("skin", "Skin", [("default", "Default"), ("onyx", "Onyx")], spec.skin == Skin::Onyx, cx, |spec, on| spec.skin = if on { Skin::Onyx } else { Skin::Default })))
            .child(div().child(Self::pair("lang", "Language", [("zh", "中文"), ("en", "English")], spec.lang == Lang::En, cx, |spec, on| spec.lang = if on { Lang::En } else { Lang::Zh })))
            .child(div().child(Toggle::new("large", "Larger text", spec.font_scale > 1.0).on_change(move |on, window, cx| {
                let _ = large.update(cx, |this, cx| {
                    this.spec.font_scale = if on { 1.25 } else { 1.0 };
                    this.rebuild(window, cx);
                });
            })))
            .child(div().child(Toggle::new("contrast", "High contrast", spec.contrast).on_change(move |on, window, cx| {
                let _ = strong.update(cx, |this, cx| {
                    this.spec.contrast = on;
                    this.rebuild(window, cx);
                });
            })))
            .child(div().w(unit(200.0)).child(Slider::new("width", "Width", 160.0, 600.0, self.width).step(10.0).reading(true).on_move(move |value, _, cx| {
                let _ = wide.update(cx, |this, cx| {
                    this.width = value;
                    cx.notify();
                });
            })));
        let states = Stack::new(("page", self.page)).gap(Size::Xl).children(self.states.iter().enumerate().map(|(at, one)| {
            Stack::new(("state", at)).gap(Size::S).child(Text::plain("name", one.name).size(Size::Xs).paint(Tone::Dim)).child(div().w_full().child(Drawn(Rc::clone(&one.draw))))
        }));
        let line = theme.colors.line;
        let body = div()
            .size_full()
            .flex()
            .bg(theme.colors.base)
            .child(div().w(unit(168.0)).h_full().flex_none().p(unit(8.0)).border_r_1().border_color(line).child(self.names.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(div().p(unit(12.0)).border_b_1().border_color(line).child(controls))
                    .child(div().id("page").flex_1().min_h_0().overflow_y_scroll().p(unit(20.0)).child(div().w(unit(self.width as f32)).child(states))),
            );
        stage(theme, body)
    }
}
