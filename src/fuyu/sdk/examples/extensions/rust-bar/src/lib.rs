use fuyu_contracts_plugins::commands::{ActionSlot, CommandsV1, Run};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{button, column, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, Watch};
use serde::{Deserialize, Serialize};

type Items = Vec<(String, Run)>;

#[derive(Default, Serialize, Deserialize)]
struct Toolbar {
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    items: Items,
    #[serde(skip)]
    notice: Option<&'static str>,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Refresh,
    Press(u64, Run),
    Listed(u64, Option<Run>, Result<Items, Failure>),
    Ran(Result<(), Failure>),
}

impl Toolbar {
    fn refresh(&mut self, cx: &mut Cx<Act>, pick: Option<Run>) {
        self.items.clear();
        self.notice = Some("loading");
        self.revision += 1;
        let revision = self.revision;
        let commands = cx.service::<CommandsV1>();
        cx.run(async move {
            let slot = ActionSlot::new("@demo/rust-bar".into(), "toolbar".into(), 1);
            let all = commands.list(Caller::default(), ()).await?;
            let items = all.into_iter()
                .filter(|c| c.action_slots.contains(&slot) && !c.plugin.is_empty() && !c.id.is_empty())
                .map(|c| (format!("{} · {}", c.plugin_title, c.title), Run::new(c.plugin, c.id)))
                .collect();
            Ok(items)
        }, move |answer| Act::Listed(revision, pick, answer));
    }
}

impl Plugin for Toolbar {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(CommandsV1::changed(), (), |()| Act::Refresh);
        self.refresh(cx, None);
    }

    fn visible(&mut self, _: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.refresh(cx, None);
        }
    }

    fn events_missed(&mut self, _: Watch, _: u64, _: u64, cx: &mut Cx<Act>) {
        self.refresh(cx, None);
    }

    fn watch_failed(&mut self, _: Watch, _: Failure, _: bool, cx: &mut Cx<Act>) {
        self.refresh(cx, None);
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let mut rows: Vec<Node> = self.items.iter().map(|(label, key)| {
            button(label.clone()).on(Act::Press(self.revision, key.clone())).into()
        }).collect();
        if let Some(key) = self.notice {
            rows.push(text(env.t(key)).into());
        } else if rows.is_empty() {
            rows.push(text(env.t("empty")).into());
        }
        rows.push(button(env.t("refresh")).on(Act::Refresh).into());
        column(rows).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.refresh(cx, None),
            Act::Press(revision, key) if revision == self.revision => self.refresh(cx, Some(key)),
            Act::Listed(revision, pick, answer) if revision == self.revision => {
                let Ok(items) = answer else {
                    self.notice = Some("failed");
                    return;
                };
                self.items = items;
                if self.notice == Some("loading") {
                    self.notice = None;
                }
                if let Some(key) = pick.filter(|key| self.items.iter().any(|(_, target)| target == key)) {
                    let commands = cx.service::<CommandsV1>();
                    cx.run(async move { commands.run(Caller::default(), key).await }, Act::Ran);
                }
            }
            Act::Ran(Err(_)) => {
                self.refresh(cx, None);
                self.notice = Some("run_failed");
            }
            _ => {}
        }
    }
}

fuyu_plugin::export!(Toolbar);

#[cfg(all(test, not(target_family = "wasm")))]
#[test]
fn changing_the_slot_with_the_command_still_installed_invalidates_the_button() {
    use std::sync::Arc;

    use fuyu_contracts_plugins::commands::{Command, FakeCommands};
    use fuyu_plugin::fake::Fake;

    let slot = ActionSlot::new("@demo/rust-bar".into(), "toolbar".into(), 1);
    let add = Command::new().with_plugin("@demo/node-counter".into()).with_id("add".into())
        .with_plugin_title("Node".into()).with_title("Add".into());
    let commands = Arc::new(FakeCommands::default());
    commands.set_commands(vec![add.clone().with_action_slots(vec![slot])]);
    let mut app = Fake::<Toolbar>::new().locale("en").serve::<CommandsV1>(commands.clone()).start();
    let page = Surface::page("main");
    app.click(&page, "Node · Add");
    let expected = [Run::new("@demo/node-counter".into(), "add".into())];
    assert_eq!(commands.ran(), expected);
    commands.set_commands(vec![add]);
    app.click(&page, "Node · Add");
    assert_eq!(commands.ran(), expected);
    assert!(app.texts(&page).contains(&"No actions available".to_owned()));
}
