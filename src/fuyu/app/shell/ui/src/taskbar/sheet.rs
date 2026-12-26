use std::rc::Rc;

use app_kit::stage;
use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, Render, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::StripHost;
use crate::letters::lettered;

pub struct Sheet {
    host: Rc<dyn StripHost>,
    pub(super) name: SharedString,
    light: bool,
}

impl Sheet {
    pub fn new(host: Rc<dyn StripHost>, name: SharedString, light: bool) -> Self {
        Self { host, name, light }
    }

    pub fn light(&mut self, light: bool, cx: &mut Context<Self>) {
        if self.light != light {
            self.light = light;
            cx.notify();
        }
    }
}

#[derive(IntoElement)]
struct Inside(Rc<dyn StripHost>);

impl RenderOnce for Inside {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.content(window, cx)
    }
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.host.theme(self.light, cx);
        let strip = lettered(&theme)
            .id("taskbar strip")
            .role(Role::Group)
            .aria_label(self.name.clone())
            .size_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .child(Inside(Rc::clone(&self.host)));
        stage(theme, strip)
    }
}
