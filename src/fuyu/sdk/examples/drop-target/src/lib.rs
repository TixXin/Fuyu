use fuyu_plugin::view::{Columns, List, Look, Size, column, icon, row, row_item, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Row, Surface, Texts};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    last: Option<(String, usize)>,
    last_list: Option<String>,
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
            let item = row_item(id, env.t(id));
            if env.supports_node("icon") { item.lead(icon(name).size(Size::Xl)) } else { item }
        };
        let grid = |id: &str, rows: Vec<Row>| {
            let list = List::of(id, rows)
                .name(env.t(id))
                .grid(Columns::Count(3))
                .look(Look::Tile)
                .takes("dock-files");
            column([list]).title(env.t(id)).grow()
        };
        let pinned = grid("dock", vec![tile("editor", "file-text"), tile("photos", "image")]);
        let running = grid("running", vec![tile("editor", "file-text")]);
        let status = match &self.last {
            Some((target, count)) => {
                let list = self.last_list.as_deref().unwrap_or("dock");
                env.tf("result", &[("list", &env.t(list)), ("target", &env.t(target)), ("count", count)])
            }
            None => env.t("hint").to_owned(),
        };
        column([Node::from(row([pinned, running])), text(status).into()]).padded().into()
    }

    fn act(&mut self, action: String, cx: &mut Cx<String>) {
        if action != "dock-files" {
            return;
        }
        let Some(list @ ("dock" | "running")) = cx.list() else { return };
        let target = match (list, cx.row()) {
            (_, Some("editor")) => "editor",
            ("dock", Some("photos")) => "photos",
            (_, None) => "blank",
            _ => return,
        };
        let Some(paths) = cx.value::<Vec<String>>() else { return };
        self.last_list = Some(list.to_owned());
        self.last = Some((target.to_owned(), paths.len()));
    }
}

fuyu_plugin::export!(Dock);
