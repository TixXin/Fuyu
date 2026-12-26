use fuyu_contracts_island::{CloseWindow, IslandV1};
use fuyu_plugin::{
    Cx, Env, Node, Plugin, Surface, Texts, api::Caller,
    view::{Align, button, column, row, text},
};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
pub struct Counter {
    count: u16,
}

#[derive(Deserialize, Serialize)]
pub enum Act {
    Add,
    Undo,
    Reset,
    Close,
}

impl Plugin for Counter {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Add => self.count = self.count.saturating_add(1).min(999),
            Act::Undo => self.count = self.count.saturating_sub(1),
            Act::Reset => self.count = 0,
            Act::Close => {
                let Some(surface) = cx.surface() else { return };
                let request = CloseWindow::new(surface.id.clone());
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.close_window(Caller::default(), request).await });
            }
        }
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let number = text(self.count.to_string()).bold();
        if !env.supports_node("stack") || !env.supports_node("button") {
            return number.into();
        }
        let frame = env.frame();
        let vertical = frame.height > frame.width;
        let close = button(env.t("close")).ghost().on(Act::Close);
        if frame.width.max(frame.height) < 288 {
            return close.into();
        }
        let items = [
            Node::from(number),
            button(env.t("add")).primary().disabled(self.count >= 999).on(Act::Add).into(),
            button(env.t("undo")).disabled(self.count == 0).on(Act::Undo).into(),
            button(env.t("reset")).ghost().on(Act::Reset).into(),
            close.into(),
        ];
        if vertical {
            column(items).align(Align::Center).padded().into()
        } else {
            row(items).align(Align::Between).padded().into()
        }
    }
}

fuyu_plugin::export!(Counter);
