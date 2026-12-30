mod control;

use std::collections::HashMap;

use app_kernel::{SwitchError, SwitchSnapshot};
use app_kit::{Arrive, Theme, toast::Toast};
use gpui::{App, AppContext, Context, Div, SharedString, Window};

use crate::{Word, fresh::{FreshSettings, pages, try_update::TryUpdate}};

#[derive(Default)]
pub(in crate::fresh) struct PageArrival {
    animation: Arrive,
    visit: u64,
}

impl PageArrival {
    pub(in crate::fresh) fn start(&mut self, from: f32, cx: &App) {
        self.visit += 1;
        self.animation.start(from, cx);
    }

    pub(in crate::fresh) fn dress(&self, window: &Window, cx: &App) -> impl Fn(Div) -> Div + use<> {
        self.animation.dress(window, cx)
    }
}

#[derive(Default)]
pub(in crate::fresh) struct Uninstalls {
    inactive: bool,
    generation: u64,
    next: u64,
    pending: HashMap<String, (u64, SwitchSnapshot)>,
}

impl Uninstalls {
    pub(in crate::fresh) fn activation(&mut self, active: bool, cx: &mut Context<FreshSettings>) {
        self.inactive = !active;
        self.generation += 1;
        cx.notify();
    }

    fn owns(&self, id: &str, number: u64) -> bool {
        self.pending.get(id).is_some_and(|(owner, _)| *owner == number)
    }
}

#[derive(Clone)]
struct Request {
    page: SharedString,
    visit: u64,
    generation: u64,
    expected: SwitchSnapshot,
    keep_data: bool,
    target: SharedString,
}

impl Request {
    fn same(&self, other: &Self) -> bool {
        self.visit == other.visit && self.page == other.page && self.generation == other.generation
            && self.keep_data == other.keep_data && self.target == other.target
            && self.expected.same_installation(&other.expected)
    }

    fn here(&self, view: &FreshSettings) -> bool {
        self.visit == view.arrive.visit && self.page == view.at
            && pages::plugin_of(&view.at).is_none_or(|id| id == self.expected.id())
    }

    fn current(&self, view: &FreshSettings) -> bool {
        self.here(view) && self.generation == view.uninstalls.generation
            && !view.uninstalls.inactive && !view.busy.contains_key(self.expected.id())
            && !view.uninstalls.pending.contains_key(self.expected.id())
            && view.known.facts.card(self.expected.id()).is_some()
            && view.known.switches.current_for(&self.expected).is_ok()
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn forget_replaced_uninstalls(&mut self, _: &mut Context<Self>) {
        self.uninstalls.pending.retain(|id, (_, original)| {
            let current = self.known.facts.card(id).and_then(|card| self.known.switch_for(card).ok());
            if current.is_some_and(|now| original != now && !original.same_installation(now)) {
                self.busy.remove(id);
                return false;
            }
            true
        });
    }

    fn uninstall(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !request.current(self) {
            return;
        }
        let id = request.expected.id().to_owned();
        let task = self.source.uninstall_checked(&request.expected, request.keep_data);
        self.uninstalls.generation += 1;
        self.uninstalls.next += 1;
        let number = self.uninstalls.next;
        self.uninstalls.pending.insert(id.clone(), (number, request.expected.clone()));
        self.busy.insert(id.clone(), true);
        self.problem = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(task).await;
            let work = this.try_update(cx, |this, cx| {
                if !this.uninstalls.owns(&id, number) {
                    return None;
                }
                this.changes += 1;
                let parent = this.parent().filter(|_| request.here(this));
                Some((this.read(cx), parent))
            }).flatten();
            let Some((read, parent)) = work else { return };
            read.await;
            this.try_update_in(cx, |this, window, cx| {
                if !this.uninstalls.owns(&id, number) {
                    return;
                }
                this.uninstalls.pending.remove(&id);
                this.busy.remove(&id);
                cx.notify();
                if this.uninstalls.next == number || result.is_err() {
                    this.report_uninstall(&request, parent, result, window, cx);
                }
            });
        }).detach();
    }

    fn report_uninstall(
        &mut self,
        request: &Request,
        parent: Option<&'static str>,
        result: Result<(), SwitchError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = request.expected.id();
        let lang = Theme::of(cx).lang;
        if let Err(error) = result {
            let why = match error {
                SwitchError::Busy => Word::UninstallBusy,
                SwitchError::Conflict | SwitchError::NotInstalled => Word::UninstallChanged,
                _ => Word::UninstallUnknown,
            };
            self.say_problem_of(&request.target, Word::NotDone, why.text(lang), cx);
            return;
        }
        let returned = match self.known.switches.current_for(&request.expected) {
            Ok(_) => false,
            Err(SwitchError::NotInstalled) if !self.known.facts.has_plugin(id) => {
                self.arrive.visit == request.visit + 1 && parent == Some(self.at.as_ref())
            }
            Err(_) => return,
        };
        if !request.here(self) && !returned {
            return;
        }
        self.shelf.uninstalled(id);
        if pages::plugin_of(&self.at) == Some(id) && let Some(above) = self.parent() {
            self.enter(above.into(), window, cx);
        }
        let handle = window.window_handle();
        let words = Word::Uninstalled.text(lang).replace("{}", &request.target);
        cx.defer(move |cx| {
            Toast::new("uninstalled", words).show_over(handle, cx);
        });
    }
}
