use fuyu_contracts_island::{
    CloseWindow, IslandV1, OpenInstance, OpenWindow, UpdateWindow, WindowBounds, WindowInfo,
};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts, Watch, api::Caller, view};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct Demo {
    #[serde(skip)]
    watch: Option<Watch>,
    #[serde(skip)]
    latest: Option<WindowInfo>,
    #[serde(skip)]
    list: String,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Run(String),
    Changed(WindowInfo),
    Listed(Result<Vec<WindowInfo>, Failure>),
}

impl Plugin for Demo {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.watch = Some(cx.watch(IslandV1::window_changed(), (), Act::Changed));
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        if let Some(watch) = self.watch.take() {
            cx.unwatch(watch);
        }
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Window {
            return view::text(&surface.id).into();
        }
        let mut rows = Vec::<Node>::new();
        for key in ["open", "move", "pass", "hide", "show", "close", "list"] {
            rows.push(view::button(env.t(key)).on(Act::Run(key.into())).into());
        }
        if let Some(info) = &self.latest {
            let status = if info.closed { "closed" } else if info.visible { "shown" } else { "hidden" };
            rows.push(view::text(format!("{} · {} · {}, {}", info.id, env.t(status), info.bounds.x, info.bounds.y)).into());
        }
        rows.push(view::text(format!("[{}]", self.list)).into());
        view::column(rows).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let key = match act {
            Act::Changed(info) => {
                self.latest = Some(info);
                return;
            }
            Act::Listed(result) => {
                self.list = match result {
                    Ok(all) => all.into_iter().map(|info| info.id).collect::<Vec<_>>().join(", "),
                    Err(error) => error.code,
                };
                return;
            }
            Act::Run(key) => key,
        };
        let island = cx.service::<IslandV1>();
        let second = OpenInstance { window: "doc".into(), instance: Some("two".into()), at: None };
        let mut change = UpdateWindow { id: second.id(), ..Default::default() };
        match key.as_str() {
            "move" => {
                change.title = Some(cx.t("copy").to_owned());
                change.bounds = Some(WindowBounds { x: 100, y: 100, width: 500, height: 320 });
            }
            "pass" => change.click_through = Some(true),
            "hide" => change.visible = Some(false),
            "show" => {
                change.click_through = Some(false);
                change.visible = Some(true);
            }
            "open" | "close" | "list" => {}
            _ => return,
        }
        cx.run(async move {
            match key.as_str() {
                "open" => {
                    island.open_window(Caller::default(), OpenWindow::new("doc".into())).await?;
                    island.open_instance(Caller::default(), second).await?;
                }
                "close" => island.close_window(Caller::default(), CloseWindow::new(second.id())).await?,
                "list" => {}
                _ => island.update_window(Caller::default(), change).await?,
            }
            island.windows(Caller::default(), ()).await
        }, Act::Listed);
    }
}

fuyu_plugin::export!(Demo);
