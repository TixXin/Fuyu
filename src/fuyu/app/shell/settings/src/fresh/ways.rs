use app_kit::{
    Lang, Opt, Size, Theme,
    form::{Control, Field, FormEvent, Section, Value},
    look_card::{LookCard, LookWall, Scene},
};
use app_shell_core::{open::{collapse::{CollapseMode, Trigger}, scenes::When}, place::TuckStyle};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, home::Act, pages, themes::{head, island_colors}};
use crate::{Word, pages as old, row::{Say, say}};

pub(super) const OPENS: &str = "island/trigger";
pub(super) const CLOSES: &str = "island/collapse";
pub(super) const TUCKS: &str = "island/scenes.when";
pub(super) const EDGE: &str = "island/tuck.style";
pub(super) const ONE_PAGE: &str = "island/collapse_by_page.";
pub(super) const ADD_PAGE: &str = "ways/add-page";
const COLUMNS: u16 = 3;
const PANEL: (f32, f32) = (0.7, 0.62);
const CARD: (f32, f32) = (0.46, 0.4);
const BAR: (f32, f32) = (0.36, 0.22);

const TRY: Say = ("鼠标停上去，看上面演一遍", "Point at one and watch it play above");
const EXCEPT: Say = ("没列出来的页，都照上面的来", "Pages not listed here do what is chosen above");
const ADD: Say = ("添加一个页面", "Add a page");
const PICK: Say = ("选一个", "Choose one");
const ADD_HINT: Say = ("选「点别处」时，悬停展开后没点过岛的，鼠标离开仍会收起", "With Click elsewhere, an island you only hovered still closes when the pointer leaves");

struct Way {
    act: Act,
    note: Say,
    scene: Scene,
}

fn scene((wide, high): (f32, f32), pointer: Option<(f32, f32)>) -> Scene {
    Scene { wide, high, pointer }
}

fn way(key: &str, id: &str) -> Option<Way> {
    let (act, note, scene) = match (key, id) {
        (OPENS, "hover") => (Act::Open(Trigger::Hover), ("停上去就打开", "Opens when you point at it"), scene(PANEL, Some((0.6, 0.3)))),
        (OPENS, "preview") => (Act::Open(Trigger::Preview), ("先出小卡，点它再打开", "A small card, then click"), scene(CARD, Some((0.56, 0.22)))),
        (OPENS, "click") => (Act::Open(Trigger::Click), ("点一下才打开", "Opens only when clicked"), scene(BAR, Some((0.56, 0.12)))),
        (CLOSES, "leave") => (Act::Close(CollapseMode::Leave), ("移开就收", "Closes when you move away"), scene(PANEL, Some((0.89, 0.66)))),
        (CLOSES, "outside") => (Act::Close(CollapseMode::Outside), ("点岛外面才收", "Closes on a click outside"), scene(PANEL, Some((0.2, 0.74)))),
        (CLOSES, "manual") => (Act::Close(CollapseMode::Manual), ("只认收起按钮和快捷键", "Only the button or a shortcut"), scene(PANEL, Some((0.79, 0.07)))),
        (TUCKS, "never") => (Act::Tuck(When::Never), ("一直在", "Always there"), scene(BAR, None)),
        (TUCKS, "scenes") => (Act::Tuck(When::Scenes), ("比如有程序全屏时", "In full screen, for example"), scene((0.36, 0.08), None)),
        (TUCKS, "idle") => (Act::Tuck(When::Idle), ("一会儿没动静就藏", "After a quiet while"), scene((0.28, 0.06), None)),
        (EDGE, "edge") => (Act::Edge(TuckStyle::Edge), ("看得清，也好点", "Easy to see and to hit"), scene((0.36, 0.1), None)),
        (EDGE, "line") => (Act::Edge(TuckStyle::Line), ("几乎不占地方", "Takes almost no room"), scene((0.36, 0.04), None)),
        (EDGE, "hidden") => (Act::Edge(TuckStyle::Hidden), ("推到屏幕边照样出来", "The screen edge still wakes it"), scene((0.0, 0.0), None)),
        _ => return None,
    };
    Some(Way { act, note, scene })
}

fn counted((zh, en): Say, count: impl std::fmt::Display, lang: Lang) -> String {
    say((zh, en), lang).replace("{}", &count.to_string())
}

pub(super) fn exceptions(sections: &mut Vec<Section>, usual: CollapseMode, lang: Lang) {
    let Some(section) = sections.iter_mut().find(|section| section.fields.iter().any(|field| field.key.starts_with(ONE_PAGE))) else { return };
    let is_set = |field: &Field| field.control.value() != Some(Value::Text(SharedString::default()));
    let (set, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut section.fields).into_iter().partition(is_set);
    section.hint = say(EXCEPT, lang);
    section.fields = set;
    if rest.is_empty() {
        return;
    }
    let options = std::iter::once(Opt::new("", say(PICK, lang)))
        .chain(rest.into_iter().filter_map(|field| Some(Opt::new(field.key.strip_prefix(ONE_PAGE)?.to_owned(), field.title.clone()))))
        .collect::<Vec<_>>();
    let search = options.len() > 10;
    let mut add = Field::new(ADD_PAGE, say(ADD, lang), Control::Select { options, value: SharedString::default(), search }).icon("plus");
    if usual != CollapseMode::Outside {
        add = add.help(say(ADD_HINT, lang));
    }
    section.fields.push(add);
}

pub(super) fn added(value: &Value, usual: CollapseMode) -> Option<(SharedString, Value)> {
    let Value::Text(page) = value else { return None };
    let mode = if usual == CollapseMode::Manual { "leave" } else { "manual" };
    (!page.is_empty()).then(|| (format!("{ONE_PAGE}{page}").into(), Value::Text(mode.into())))
}

impl FreshSettings {
    fn choices(&self, key: &str, lang: Lang) -> Option<(SharedString, Vec<Opt>, SharedString)> {
        let now = self.known.now(lang);
        let fields = ["opening", "tuck"].into_iter().filter_map(old::find).flat_map(|page| page.sections(&now)).flat_map(|section| section.fields);
        let field = fields.into_iter().find(|field| field.key == key)?;
        match field.control {
            Control::Choice { options, value, .. } | Control::Select { options, value, .. } => Some((field.title, options, value)),
            _ => None,
        }
    }

    pub(super) fn way_now(&self, page: &str, lang: Lang) -> Option<String> {
        let island = &self.known.island;
        let waits = |millis: f64| counted(("等 {} 毫秒", "After {} ms"), millis.round(), lang);
        match page {
            pages::OPENING => (island.trigger != Trigger::Click).then(|| counted(("停 {} 毫秒", "Hover {} ms"), island.open_delay_ms.round(), lang)),
            pages::CLOSING => {
                let wait = (island.collapse != CollapseMode::Manual).then(|| waits(island.close_delay_ms));
                let count = island.collapse_by_page.len();
                let others = (count > 0).then(|| counted(("{} 个例外", "Exceptions: {}"), count, lang));
                let words: Vec<_> = wait.into_iter().chain(others).collect();
                (!words.is_empty()).then(|| words.join(" · "))
            }
            pages::TUCK => {
                let (_, options, value) = self.choices(EDGE, lang)?;
                options.into_iter().find(|option| option.id == value).map(|option| option.label.to_string())
            }
            pages::GESTURES => {
                use app_shell_core::bar::gestures::Gesture::Nothing;
                let all = &island.gestures;
                let count = [&all.double_click, &all.middle_click, &all.wheel_up, &all.wheel_down].into_iter().filter(|one| **one != Nothing).count();
                (count > 0).then(|| counted(("{} 个手势有动作", "Gestures in use: {}"), count, lang))
            }
            super::open_apps::PAGE => {
                let quiet = if island.scenes.quiet_in_fullscreen { ("游戏勿扰开着", "Quiet in games") } else { ("游戏勿扰关着", "Not quiet in games") };
                let count = island.scenes.apps.len();
                let apps = (count > 0).then(|| counted(("名单里 {} 个软件", "Apps listed: {}"), count, lang));
                Some(std::iter::once(say(quiet, lang).to_string()).chain(apps).collect::<Vec<_>>().join(" · "))
            }
            _ => None,
        }
    }

    fn way_wall(&self, key: &'static str, theme: &Theme, cx: &Context<Self>) -> Option<LookWall> {
        let (title, options, value) = self.choices(key, theme.lang)?;
        let colors = island_colors(&self.known.look.shown, theme);
        let cards = options.into_iter().filter_map(|option| {
            let Way { act, note, scene } = way(key, &option.id)?;
            let (shown, picked) = (cx.weak_entity(), cx.weak_entity());
            let id = option.id.clone();
            Some(LookCard::new(SharedString::from(format!("{key}-{}", option.id)), option.label, colors)
                .scene(scene, self.stage.wall_picture())
                .note(say(note, theme.lang))
                .picked(option.id == value)
                .on_hover(move |over, window, cx| {
                    let _ = shown.update(cx, |this, cx| this.act(act, over, window, cx));
                })
                .on_press(move |window, cx| {
                    let event = FormEvent::Change { key: key.into(), value: Value::Text(id.clone()) };
                    let _ = picked.update(cx, |this, cx| this.topic_event(&event, window, cx));
                }))
        }).collect::<Vec<_>>();
        Some(LookWall::new(key, title, COLUMNS).cards(cards))
    }

    pub(super) fn ways(&self, theme: &Theme, _: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let is_deep = pages::is_deep(&self.at);
        let parts = [(pages::OPENING, OPENS, Word::TabOpening), (pages::CLOSING, CLOSES, Word::TabClosing), (pages::TUCK, TUCKS, Word::TabTuck)];
        let parts = parts.into_iter().filter(|(page, ..)| !is_deep || self.at == *page).map(|(page, key, title)| {
            let title = title.shared(lang);
            let tip = if is_deep || page == pages::OPENING { say(TRY, lang) } else { SharedString::default() };
            let head = if is_deep { self.deep_head(title, tip, theme, cx) } else {
                let more = self.more(page, &title, lang, cx);
                head(page, title, tip, more, theme).into_any_element()
            };
            div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head).children(self.way_wall(key, theme, cx))
        });
        let edge = (self.at == pages::TUCK).then(|| {
            let title = self.choices(EDGE, lang).map(|(title, ..)| title).unwrap_or_default();
            super::body::headed(title, div().w_full().children(self.way_wall(EDGE, theme, cx)), theme)
        });
        div().w_full().flex().flex_col().gap(theme.space(Size::L)).children(parts).children(edge).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Facts, row::key, tests::source::offer};

    #[test]
    fn every_choice_has_a_picture() {
        let (now, facts) = (app_shell_core::settings::IslandSettings::default(), Facts::default());
        for wanted in [OPENS, CLOSES, TUCKS, EDGE] {
            let parts = crate::island::OPENING.iter().chain(crate::island::TUCK);
            let field = parts.flat_map(|part| part.fields(&now, &facts, Lang::Zh)).find(|field| field.key == wanted).unwrap();
            let (Control::Choice { options, .. } | Control::Select { options, .. }) = field.control else { panic!("{wanted}") };
            assert!(options.len() == 3 && options.iter().all(|option| way(wanted, &option.id).is_some()), "{wanted}");
        }
    }

    #[test]
    fn only_pages_with_their_own_way_are_listed_and_the_rest_can_be_added() {
        let facts = Facts { pages: vec![offer("a"), offer("b")], ..Facts::default() };
        let mut now = app_shell_core::settings::IslandSettings::default();
        now.collapse_by_page.insert(facts.pages[0].key.clone(), CollapseMode::Manual);
        let part = crate::island::OPENING.last().unwrap();
        let mut sections = vec![Section { fields: part.fields(&now, &facts, Lang::Zh), ..Section::default() }];
        exceptions(&mut sections, now.collapse, Lang::Zh);
        let keys: Vec<_> = sections[0].fields.iter().map(|field| field.key.to_string()).collect();
        assert_eq!(keys, [key(&format!("collapse_by_page.{}", facts.pages[0].key)).to_string(), ADD_PAGE.to_owned()]);
        let (added, mode) = added(&Value::Text(facts.pages[1].key.clone().into()), CollapseMode::Manual).unwrap();
        assert!(added.ends_with(&facts.pages[1].key) && mode == Value::Text("leave".into()));
    }
}
