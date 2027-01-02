use super::settings::{Opens, Reveals, WingEdge, WingSettings};

pub const LOOK_AGAIN_MS: u64 = 100;
const ITEM_REST_MS: f64 = 65.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Handle,
    Strip,
    Drawer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    opens: Opens,
    reveals: Reveals,
    hover_ms: f64,
    leave_ms: f64,
    has_strip: bool,
    pinned: bool,
}

impl Rules {
    pub fn new(settings: &WingSettings, edge: WingEdge, count: usize) -> Self {
        Self {
            opens: settings.opens,
            reveals: settings.reveals,
            hover_ms: settings.hover_delay_ms,
            leave_ms: settings.leave_delay_ms,
            has_strip: settings.strip && count > 0,
            pinned: settings.side(edge).pinned,
        }
    }

    fn first(&self) -> View {
        if self.has_strip && self.reveals != Reveals::Auto {
            View::Strip
        } else {
            View::Drawer
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Next {
    Open,
    Leave,
    Page(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wing {
    view: View,
    inside: bool,
    shy: bool,
    next: Option<(f64, Next)>,
}

impl Wing {
    pub const fn view(&self) -> View {
        self.view
    }

    pub fn is_open(&self) -> bool {
        self.view != View::Handle
    }

    pub fn watches_leave(&self, rules: &Rules) -> bool {
        self.is_open() && !rules.pinned && rules.opens == Opens::Hover
    }

    pub fn forget_pointer(&mut self) {
        self.inside = self.is_open() && (self.inside || matches!(self.next, Some((_, Next::Leave))));
        self.shy = false;
        self.next = None;
    }

    pub fn due(&self) -> Option<f64> {
        self.next.as_ref().map(|(at, _)| *at)
    }

    pub fn pointer(&mut self, inside: bool, now: f64, rules: &Rules) {
        if self.inside == inside {
            return;
        }
        self.inside = inside;
        self.next = None;
        if !inside {
            self.shy = false;
            self.leave_soon(now, rules);
        } else if !self.is_open() && !self.shy && rules.opens == Opens::Hover {
            self.next = Some((now + rules.hover_ms, Next::Open));
        }
    }

    pub fn over_item(&mut self, page: Option<&str>, now: f64, rules: &Rules) {
        if rules.reveals != Reveals::HoverItem || !self.is_open() {
            return;
        }
        match page {
            Some(_) if self.watches_leave(rules) && !self.inside => {}
            Some(page) => self.next = Some((now + ITEM_REST_MS, Next::Page(page.to_owned()))),
            None if matches!(self.next, Some((_, Next::Page(_)))) => self.next = None,
            None => {}
        }
    }

    fn leave_soon(&mut self, now: f64, rules: &Rules) {
        if self.watches_leave(rules) && !self.inside {
            self.next = Some((now + rules.leave_ms, Next::Leave));
        }
    }

    pub fn tick(&mut self, now: f64, busy: bool, rules: &Rules) -> Option<String> {
        let (_, next) = self.next.take_if(|(at, _)| *at <= now)?;
        match next {
            Next::Open => self.view = rules.first(),
            Next::Leave if busy => self.leave_soon(now, rules),
            Next::Leave => self.close(),
            Next::Page(page) => {
                self.view = View::Drawer;
                return Some(page);
            }
        }
        None
    }

    pub fn press(&mut self, rules: &Rules) {
        if !self.is_open() {
            self.next = None;
            self.view = rules.first();
        }
    }

    pub fn show_page(&mut self) {
        self.next = None;
        self.view = View::Drawer;
    }

    pub fn close(&mut self) {
        self.close_at(self.inside);
    }

    pub fn close_at(&mut self, over_handle: bool) {
        self.view = View::Handle;
        self.next = None;
        self.inside = over_handle;
        self.shy = over_handle;
    }

    pub fn lost_keyboard(&mut self, rules: &Rules) {
        if rules.opens == Opens::Click && !rules.pinned && self.is_open() {
            self.close();
        }
    }

    pub fn settle(&mut self, now: f64, rules: &Rules) {
        let stranded = self.view == View::Strip && !rules.has_strip;
        if rules.pinned || stranded {
            self.view = View::Drawer;
        }
        let stale = match &self.next {
            Some((_, Next::Open | Next::Leave)) => rules.pinned || rules.opens != Opens::Hover,
            Some((_, Next::Page(_))) => {
                rules.reveals != Reveals::HoverItem
                    || !rules.has_strip
                    || (self.watches_leave(rules) && !self.inside)
            }
            None => false,
        };
        if stale {
            self.next = None;
        }
        if self.next.is_none() {
            self.leave_soon(now, rules);
        }
    }
}
