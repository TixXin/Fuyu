use fuyu_plugin::{
    Cx, Env, Node, Plugin, Point, Surface, Texts,
    view::{Control, Field, Section, Tone, button, column, form, text},
};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Label {
    #[serde(skip)]
    accent: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    Toggle,
}

fn sample(surface: &Surface) -> bool {
    surface.point == Point::Settings && surface.id == "sample" && surface.instance.is_none()
}

impl Plugin for Label {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let caption = env.try_setting::<String>("caption").ok().flatten().unwrap_or_default();
        let tone = if self.accent { Tone::Accent } else { Tone::Plain };
        if !["stack", "form", "button"].into_iter().all(|kind| env.supports_node(kind)) {
            return text(caption).tone(tone).into();
        }
        let field = Field::new("caption", env.t("label"), Control::status(caption, tone));
        let title = env.t(if self.accent { "restore" } else { "highlight" });
        column([
            Node::from(form([Section::new(vec![field])])),
            button(title).on(Act::Toggle).into(),
        ]).into()
    }

    fn act(&mut self, Act::Toggle: Act, cx: &mut Cx<Act>) {
        let Some(surface) = cx.surface().filter(|s| sample(s) && cx.is_visible(s)).cloned() else { return };
        self.accent = !self.accent;
        cx.redraw(&surface);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, _: &mut Cx<Act>) {
        if sample(surface) && !visible { self.accent = false; }
    }
}

fuyu_plugin::export!(Label);
