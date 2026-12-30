use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::{Caller, Json, WidgetContext};
use fuyu_plugin::view::{Size, button, column, row, text};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{TimerV1, Wait};
use serde::{Deserialize, Serialize};

const WIDGET: &str = "city";
const MAX_CARDS: usize = 32;
const MAX_WAITS_PER_CARD: usize = 8;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum City {
    Hangzhou,
    Suzhou,
}

impl City {
    fn key(self) -> &'static str {
        match self {
            Self::Hangzhou => "hangzhou",
            Self::Suzhou => "suzhou",
        }
    }

    fn millis(self) -> u64 {
        match self {
            Self::Hangzhou => 8_000,
            Self::Suzhou => 2_000,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[non_exhaustive]
pub struct Pick {
    instance: String,
    revision: u64,
    city: City,
}

#[derive(Serialize, Deserialize)]
#[non_exhaustive]
pub enum Act {
    Choose(Pick),
    #[serde(skip)]
    Finished(Arc<Pick>, bool),
}

enum Stage {
    Waiting,
    Sent,
    Failed,
    Busy,
}

#[derive(Default)]
struct Card {
    waits: usize,
    latest: Option<(Arc<Pick>, Stage)>,
}

#[derive(Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Cities {
    #[serde(skip)]
    cards: BTreeMap<String, Card>,
}

fn instance(surface: &Surface) -> Option<&str> {
    if surface.point != Point::Widget || surface.id != WIDGET {
        return None;
    }
    surface.instance.as_deref().filter(|id| !id.is_empty())
}

fn current(surface: &Surface, env: &Env) -> Option<Box<WidgetContext>> {
    let id = instance(surface)?;
    env.frame().widget.filter(|widget| widget.instance == id && env.widget_instance() == Some(id))
}

fn city_key(widget: &WidgetContext) -> &'static str {
    match widget.config.get("city") {
        None => "shanghai",
        Some(value) => match value.as_str() {
            Some("shanghai") => "shanghai",
            Some("hangzhou") => "hangzhou",
            Some("suzhou") => "suzhou",
            _ => "unknown",
        },
    }
}

impl Cities {
    fn status(&self, widget: &WidgetContext, env: &Env) -> String {
        let card = self.cards.get(&widget.instance);
        if card.is_none() && self.cards.len() >= MAX_CARDS {
            return env.t("busy").to_owned();
        }
        if let Some((pick, stage)) = card.and_then(|card| card.latest.as_ref())
            && pick.revision == widget.revision
        {
            let label = match stage {
                Stage::Waiting => env.t("waiting"),
                Stage::Sent => env.t("sent"),
                Stage::Failed => return env.t("failed").to_owned(),
                Stage::Busy => return env.t("busy").to_owned(),
            };
            return format!("{label} · {}", env.t(pick.city.key()));
        }
        format!("{} {}", env.t("revision"), widget.revision)
    }

    fn choose(&mut self, pick: Pick, cx: &mut Cx<Act>) {
        let Some(surface) = cx.surface() else { return };
        let Some(widget) = current(surface, cx) else { return };
        if !cx.is_visible(surface) || pick.instance != widget.instance || pick.revision != widget.revision {
            return;
        }
        if self.cards.len() >= MAX_CARDS && !self.cards.contains_key(&pick.instance) {
            return;
        }
        let card = self.cards.entry(pick.instance.clone()).or_default();
        let request = Arc::new(pick);
        if card.waits >= MAX_WAITS_PER_CARD {
            card.latest = Some((request, Stage::Busy));
            return;
        }
        card.latest = Some((Arc::clone(&request), Stage::Waiting));
        card.waits += 1;
        let timer = cx.service::<TimerV1>();
        let wait = Wait::new(request.city.millis());
        cx.run(
            async move { timer.wait(Caller::default(), wait).await },
            move |result| Act::Finished(request, result.is_ok()),
        );
    }

    fn hide(&mut self, id: &str) {
        if let Some(card) = self.cards.get_mut(id) {
            card.latest = None;
            if card.waits == 0 {
                self.cards.remove(id);
            }
        }
    }

    fn finish(&mut self, request: &Arc<Pick>, ok: bool, cx: &mut Cx<Act>) {
        let id = &request.instance;
        let Some(card) = self.cards.get_mut(id) else { return };
        card.waits -= 1;
        let Some((latest, stage)) = &mut card.latest else {
            if card.waits == 0 {
                self.cards.remove(id);
            }
            return;
        };
        if !Arc::ptr_eq(latest, request) || !matches!(stage, Stage::Waiting) {
            return;
        }
        let target = Surface::new(Point::Widget, WIDGET).with_instance(Some(id.clone()));
        if !cx.is_visible(&target) {
            self.hide(id);
            return;
        }
        *stage = if ok { Stage::Sent } else { Stage::Failed };
        if ok {
            let patch = [("city".to_owned(), Json::from(request.city.key()))].into();
            cx.only_update_widget(id, request.revision, patch);
        }
        cx.redraw(&target);
    }
}

impl Plugin for Cities {
    type Act = Act;
    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        let Some(widget) = current(surface, env) else { return text(env.t("legacy")).into() };
        let title = format!("{} {} · {}", env.t("current"), env.t(city_key(&widget)), widget.instance);
        let heading = text(title).bold().lines(1);
        if !env.supports_node("stack") || !env.supports_node("button") {
            return heading.into();
        }
        let choose = |label, city| {
            let pick = Pick { instance: widget.instance.clone(), revision: widget.revision, city };
            button(env.t(label)).with_size(Size::S).on(Act::Choose(pick))
        };
        let controls = row([choose("slow", City::Hangzhou), choose("fast", City::Suzhou)])
            .gap(Size::Xs).wrap();
        column([
            Node::from(heading),
            text(self.status(&widget, env)).dim().size(Size::S).lines(1).into(),
            controls.into(),
        ]).gap(Size::Xs).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Choose(pick) => self.choose(pick, cx),
            Act::Finished(request, ok) => self.finish(&request, ok, cx),
        }
        cx.redraw(&Surface::new(Point::Widget, WIDGET));
    }

    fn visible(&mut self, surface: &Surface, visible: bool, _: &mut Cx<Act>) {
        if !visible && let Some(id) = instance(surface) {
            self.hide(id);
        }
    }

    fn stop(&mut self, _: &mut Cx<Act>) {
        self.cards.clear();
    }
}

fuyu_plugin::export!(Cities);
