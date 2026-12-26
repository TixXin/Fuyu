use fuyu_contracts_island::{CloseWindow, IslandV1, OpenWindow, UpdateWindow};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{button, column, row, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_capture::screen::ScreenV1;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Demo {
    #[serde(skip)]
    ids: String,
    #[serde(skip)]
    error: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    List,
    Open,
    Panel,
    Show(bool),
    Close,
    Listed(Result<Vec<String>, Failure>),
    Done(Result<(), Failure>),
}

impl Plugin for Demo {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.id == "strip" {
            let frame = env.frame();
            let look = env.t(if frame.dark { "dark" } else { "light" });
            let title = format!("{} · {look} {}×{}", env.t("panel"), frame.width, frame.height);
            return button(title).on(Act::Panel).into();
        }
        let mut controls = vec![
            Node::from(button(env.t("list")).on(Act::List)),
            button(env.t("open")).primary().on(Act::Open).into(),
            row([
                button(env.t("hide")).on(Act::Show(false)),
                button(env.t("show")).on(Act::Show(true)),
            ]).into(),
            button(env.t("close")).on(Act::Close).into(),
        ];
        if !self.ids.is_empty() {
            controls.push(text(self.ids.clone()).with_selectable(true).into());
        }
        if let Some(code) = &self.error {
            controls.push(text(format!("{} · {code}", env.t("failed"))).into());
        }
        column(controls).into()
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        if cx.setting_changed("display") && cx.is_visible(&Surface::new(Point::Window, "strip")) {
            let island = cx.service::<IslandV1>();
            let update = UpdateWindow { id: "strip".into(), ..Default::default() };
            cx.run(async move { island.update_window(Caller::default(), update).await }, Act::Done);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        self.error = None;
        match act {
            Act::List => {
                let screen = cx.service::<ScreenV1>();
                cx.run(async move {
                    let list = screen.displays(Caller::default(), ()).await?;
                    Ok(list.displays.into_iter().map(|d| d.id).collect())
                }, Act::Listed);
            }
            Act::Open | Act::Panel => {
                let id = if matches!(act, Act::Panel) { "panel" } else { "strip" };
                let open = OpenWindow::new(id.into());
                cx.run(async move { island.open_window(Caller::default(), open).await }, Act::Done);
            }
            Act::Show(visible) => {
                let update = UpdateWindow { id: "strip".into(), visible: Some(visible), ..Default::default() };
                cx.run(async move {
                    let result = island.update_window(Caller::default(), update).await;
                    if !result.as_ref().is_err_and(|error| error.is(Failure::UNSUPPORTED)) {
                        return result;
                    }
                    if visible {
                        island.open_window(Caller::default(), OpenWindow::new("strip".into())).await
                    } else {
                        island.close_window(Caller::default(), CloseWindow::new("strip".into())).await
                    }
                }, Act::Done);
            }
            Act::Close => {
                let close = CloseWindow::new("strip".into());
                cx.run(async move { island.close_window(Caller::default(), close).await }, Act::Done);
            }
            Act::Listed(Ok(ids)) => self.ids = ids.join("\n"),
            Act::Done(Ok(())) => {}
            Act::Listed(Err(error)) | Act::Done(Err(error)) => self.error = Some(error.code),
        }
    }
}

fuyu_plugin::export!(Demo);
