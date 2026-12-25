pub mod model;

use std::collections::BTreeMap;

use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Opt, Size, button, column, empty, row, select, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts};
use serde::{Deserialize, Serialize};

use crate::model::{PAGE, Tab, opening_tab, shown_tab, visible_tabs};

const NARROW_WIDTH: u32 = 420;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Calculator {
    pub tab: Tab,
    pub units: BTreeMap<String, String>,
    pub history: Vec<String>,
    pub fields: BTreeMap<String, String>,
    pub imported: bool,
    #[serde(skip)]
    active_tab: Option<Tab>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Act {
    PickTab(Tab),
    SelectTab,
    StepTab(i32),
}

impl Calculator {
    pub fn current_tab(&self, env: &Env) -> Tab {
        let hidden: Vec<String> = env.setting("hidden");
        let chosen = self.active_tab.unwrap_or_else(|| {
            let open_on: String = env.setting("openOn");
            opening_tab(self.tab, &open_on, &hidden)
        });
        shown_tab(chosen, &hidden)
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.active_tab = Some(tab);
    }

    fn prepare_open(&mut self, env: &Env) {
        let hidden: Vec<String> = env.setting("hidden");
        let open_on: String = env.setting("openOn");
        let chosen = opening_tab(self.tab, &open_on, &hidden);
        self.active_tab = Some(chosen);
    }
}

fn nav_sidebar(tabs: &[Tab], active: Tab, env: &Env) -> Node {
    let mut rows = Vec::new();
    for pair in tabs.chunks(2) {
        let mut line = Vec::new();
        for &tab in pair {
            let label = env.t(&tab.nav_key());
            let full = env.t(&tab.text_key());
            let mut item = button(label).on(Act::PickTab(tab));
            item.name = full.to_owned();
            item = if tab == active { item.primary() } else { item.ghost() };
            line.push(Node::from(item));
        }
        rows.push(Node::from(row(line).gap(Size::Xs)));
    }
    column(rows).gap(Size::Xs).into()
}

fn nav_compact(tabs: &[Tab], active: Tab, env: &Env) -> Node {
    let options = tabs.iter().map(|&tab| Opt::new(tab.id(), env.t(&tab.text_key())));
    let picker = select(env.t("page.category"), options)
        .value(active.id())
        .on(Act::SelectTab);
    let mut prev = button("‹").ghost().on(Act::StepTab(-1));
    prev.name = env.t("page.prev").to_owned();
    let mut next = button("›").ghost().on(Act::StepTab(1));
    next.name = env.t("page.next").to_owned();
    row([Node::from(prev), picker.into(), next.into()]).gap(Size::Xs).into()
}

impl Plugin for Calculator {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        let hidden: Vec<String> = env.setting("hidden");
        let tabs = visible_tabs(&hidden);
        let active = self.current_tab(env);
        let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
        let body = column([
            Node::from(text(env.t(&active.text_key())).bold()),
            empty(env.t("calc.empty")).icon("calculator").hint(env.t("calc.hint")).into(),
        ])
        .gap(Size::S)
        .grow();
        if narrow {
            column([nav_compact(&tabs, active, env), body.into()]).gap(Size::S).into()
        } else {
            let mut layout = row([nav_sidebar(&tabs, active, env), body.into()]).gap(Size::M);
            layout.narrow = NARROW_WIDTH;
            layout.into()
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage && surface.id == PAGE {
            if visible {
                self.prepare_open(cx);
            } else {
                self.active_tab = None;
            }
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "open" {
            self.prepare_open(cx);
            let island = cx.service::<IslandV1>();
            cx.send(async move {
                island.open(Caller::default(), Open { page: PAGE.to_owned() }).await
            });
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::PickTab(tab) => self.set_tab(tab),
            Act::SelectTab => {
                if let Some(tab) = cx.value::<String>().and_then(|id| Tab::from_id(&id)) {
                    self.set_tab(tab);
                }
            }
            Act::StepTab(delta) => {
                let hidden: Vec<String> = cx.setting("hidden");
                let tabs = visible_tabs(&hidden);
                if tabs.is_empty() {
                    return;
                }
                let current = self.current_tab(cx);
                let index = tabs.iter().position(|&item| item == current).unwrap_or(0);
                let len = tabs.len() as isize;
                let next = (index as isize + delta as isize).rem_euclid(len) as usize;
                self.set_tab(tabs[next]);
            }
        }
    }
}

fuyu_plugin::export!(Calculator);
