use std::rc::Rc;

use app_kit::{
    Draw, Lang, Opt, Size, Theme, Tone,
    button::Button,
    form::{Control, Value},
    group_order::{GroupOrder, OrderEvent, OrderSpec, Tray, TrayKind},
    icon::{Icon, IconSource},
    list::Row,
    text::Text,
};
use gpui::{AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div};

use super::{super::undo::{MOST, UndoOf}, FreshSettings, pages::{self, TABS as FIELD}};
use crate::{Word, pages as old, row};

const ON: &str = "on";
const OFF: &str = "off";

pub(super) struct Tabs {
    order: Entity<GroupOrder>,
    before: Vec<Vec<SharedString>>,
    busy: bool,
}

impl Tabs {
    pub(super) const fn has_undo(&self) -> bool {
        !self.before.is_empty()
    }
}

struct Shown {
    options: Vec<Opt>,
    on: Vec<SharedString>,
    least: usize,
}

impl Tabs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let order = cx.new(|cx| GroupOrder::new(OrderSpec::default(), window, cx));
        cx.subscribe_in(&order, window, FreshSettings::tabs_ordered).detach();
        Self { order, before: Vec::new(), busy: false }
    }
}

impl FreshSettings {
    pub(super) fn to_market(&self, lang: Lang, cx: &Context<Self>) -> Draw {
        let this = cx.weak_entity();
        Rc::new(move |_, _| {
            let this = this.clone();
            Button::new("to-market", Word::BrowseMarket.shared(lang)).icon("package").on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(old::MARKET.into(), window, cx));
            }).into_any_element()
        })
    }

    pub(super) fn to_plugins(&self, lang: Lang, cx: &Context<Self>) -> Draw {
        let this = cx.weak_entity();
        Rc::new(move |_, _| {
            let this = this.clone();
            Button::new("to-plugins", Word::ToPlugins.shared(lang)).icon("blocks").on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(pages::PLUGIN_LIST.into(), window, cx));
            }).into_any_element()
        })
    }

    fn tabs_shown(&self, theme: &Theme) -> Option<Shown> {
        let now = self.known.now(theme.lang);
        let key = row::key(FIELD);
        let fields = old::find("panel")?.sections(&now).into_iter().flat_map(|section| section.fields);
        match fields.into_iter().find(|field| field.key == key)?.control {
            Control::Switches { options, on, least } => Some(Shown { options, on, least }),
            _ => None,
        }
    }

    fn tabs_spec(&self, theme: &Theme, cx: &Context<Self>) -> OrderSpec {
        let lang = theme.lang;
        let mut spec = OrderSpec::new(Word::TabsTitle.shared(lang));
        spec.scroll = Some(self.scroll.clone());
        spec.empty_reason = Word::TabsNone.shared(lang);
        spec.next = Some(self.to_market(lang, cx));
        spec.disabled = !self.loaded || self.stage.tabs.busy;
        if let Some(Shown { options, on, least }) = self.tabs_shown(theme) {
            let made = |option: &Opt| {
                let facts = &self.known.facts;
                let icon = option.icon.clone()
                    .or_else(|| facts.card(option.id.split_once('#')?.0)?.icon.clone())
                    .unwrap_or_else(|| IconSource::Name("app-window".into()));
                let mut row = Row::new(option.id.clone(), option.label.clone());
                row.lead = Some(Rc::new(move |_, _| Icon::new(icon.clone()).size(Size::S).paint(Tone::Accent).into_any_element()));
                row
            };
            let shown: Vec<_> = on.iter().filter_map(|id| options.iter().find(|option| option.id == *id)).map(made).collect();
            let rest: Vec<_> = options.iter().filter(|option| !on.contains(&option.id)).map(made).collect();
            if shown.len() <= least {
                spec.locked.extend(on.iter().cloned());
            }
            if !options.is_empty() {
                let hide = Opt::new(OFF, Word::TabsHide.shared(lang)).icon("minus".into());
                let show = Opt::new(ON, Word::TabsShow.shared(lang)).icon("plus".into());
                spec = spec
                    .tray(ON, Word::TabsOn.shared(lang), shown, Tray { kind: TrayKind::Column, empty: Word::BarDropHere.shared(lang), send: show.clone(), quick: Some(hide.clone()) })
                    .tray(OFF, Word::TabsOff.shared(lang), rest, Tray { kind: TrayKind::Store, empty: Word::TabsAllOn.shared(lang), send: hide, quick: Some(show) });
            }
        }
        let this = cx.weak_entity();
        spec.on_action = Some(Rc::new(move |(id, action), window, cx| {
            let _ = this.update(cx, |this, cx| this.place_tab(&id, &action, None, window, cx));
        }));
        spec
    }

    pub(super) fn lock_tabs(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = self.tabs_spec(&Theme::of(cx), cx);
        spec.disabled = true;
        self.stage.tabs.order.update(cx, |order, cx| order.respec(spec, window, cx));
        self.stage.tabs.order.read(cx).landings().set(Vec::new());
    }

    pub(super) fn show_tabs(&self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = self.tabs_spec(&Theme::of(cx), cx);
        self.stage.tabs.order.update(cx, |order, cx| order.respec(spec, window, cx));
    }

    fn tabs_ordered(&mut self, _: &Entity<GroupOrder>, event: &OrderEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::HOME || self.side_shown() != app_shell_core::settings::Side::Open || self.stage.tabs.busy {
            return;
        }
        if let OrderEvent::Confirm(to) = event {
            self.place_tab(&to.id, &to.group, to.before.as_ref(), window, cx);
        }
    }

    fn place_tab(&mut self, id: &SharedString, group: &str, before: Option<&SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.tabs.busy {
            return;
        }
        let Some(Shown { on, least, .. }) = self.tabs_shown(&Theme::of(cx)) else { return };
        let mut next: Vec<_> = on.iter().filter(|one| *one != id).cloned().collect();
        if group == ON {
            let at = before.and_then(|before| next.iter().position(|one| one == before)).unwrap_or(next.len());
            next.insert(at, id.clone());
        }
        if next != on && next.len() >= least {
            self.write_tabs(next, on, false, window, cx);
        }
        self.show_tabs(window, cx);
    }

    fn write_tabs(&mut self, next: Vec<SharedString>, saved_before: Vec<SharedString>, undoing: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stage.tabs.busy {
            return false;
        }
        let Some(write) = self.known.keep(&row::key(FIELD), &Value::Many(next)) else { return false };
        self.stage.tabs.busy = true;
        self.changes += 1;
        self.problem = None;
        self.stage.pending_edits += 1;
        if undoing {
            self.undid(UndoOf::Tabs);
        } else {
            let before = &mut self.stage.tabs.before;
            if before.len() >= MOST {
                before.remove(0);
            }
            before.push(saved_before.clone());
            self.can_undo(UndoOf::Tabs);
        }
        self.save(write, move |this, result, window, cx| {
            this.stage.tabs.busy = false;
            this.stage.pending_edits -= 1;
            match result {
                Ok(None) => {}
                Ok(Some(path)) => this.say_problem(Word::SetAside, &path.display().to_string(), cx),
                Err(why) => {
                    if undoing {
                        let before = &mut this.stage.tabs.before;
                        if before.len() >= MOST {
                            before.remove(0);
                        }
                        before.push(saved_before);
                        this.can_undo(UndoOf::Tabs);
                    } else if this.stage.tabs.before.last() == Some(&saved_before) {
                        this.stage.tabs.before.pop();
                        this.undid(UndoOf::Tabs);
                    }
                    this.say_problem(Word::NotSaved, &why, cx);
                }
            }
            this.show_tabs(window, cx);
            this.reload(cx);
            cx.notify();
        }, window, cx);
        self.panels.look_again(cx);
        self.show_tabs(window, cx);
        cx.notify();
        true
    }

    pub(super) fn reset_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Shown { on, .. }) = self.tabs_shown(&Theme::of(cx)) else { return };
        let all = self.known.facts.pages.iter().map(|page| page.key.clone().into()).collect();
        self.write_tabs(all, on, false, window, cx);
        self.show_tabs(window, cx);
    }

    pub(in crate::fresh) fn undo_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.tabs.busy {
            return;
        }
        let Some(before) = self.stage.tabs.before.pop() else { return };
        if !self.write_tabs(before.clone(), before.clone(), true, window, cx) {
            self.stage.tabs.before.push(before);
        }
    }

    pub(super) fn tabs_panel(&self, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let title = Word::TabsTitle.shared(lang);
        let head = div().w_full().min_w_0().min_h(theme.control_height(Size::M)).flex().items_center().gap(theme.space(Size::S))
            .child(div().id("tabs-title").role(Role::Heading).aria_label(title.clone()).flex_none().child(Text::plain("title", title).size(Size::L).bold(true)));
        div().w_full().min_w_0().flex().flex_col().gap(theme.space(Size::S)).child(head).child(self.stage.tabs.order.clone()).into_any_element()
    }
}
