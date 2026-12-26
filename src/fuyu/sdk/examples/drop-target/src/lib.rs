use fuyu_plugin::view::{Columns, List, Look, Size, column, icon, row_item, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    last: Option<(String, usize)>,
}

impl Plugin for Dock {
    type Act = String;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _: &Surface, env: &Env) -> Node {
        if !env.supports_node("list") || !env.supports_node("stack") {
            return text(env.t("unavailable")).into();
        }
        let tile = |id: &str, name: &str| {
            let row = row_item(id, env.t(id));
            if env.supports_node("icon") { row.lead(icon(name).size(Size::Xl)) } else { row }
        };
        let dock = List::of("dock", [tile("editor", "file-text"), tile("photos", "image")])
            .name(env.t("dock"))
            .grid(Columns::Count(3))
            .look(Look::Tile)
            .takes("dock-files");
        let status = match &self.last {
            Some((target, count)) => env.tf("result", &[("target", &env.t(target)), ("count", count)]),
            None => env.t("hint").to_owned(),
        };
        column([Node::from(dock), text(status).into()]).padded().into()
    }

    fn act(&mut self, action: String, cx: &mut Cx<String>) {
        if action != "dock-files" {
            return;
        }
        let Some(paths) = cx.value::<Vec<String>>() else { return };
        let target = match cx.row() {
            Some("editor") => "editor",
            Some("photos") => "photos",
            None => "blank",
            _ => return,
        };
        self.last = Some((target.to_owned(), paths.len()));
    }
}

fuyu_plugin::export!(Dock);
