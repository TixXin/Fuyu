use app_shell_core::desktop::cards::Cards;
use app_shell_ui::{
    board::Piece,
    desktop::{Desktop, DesktopDeed, DesktopHost, MenuGuard},
};
use gpui::{AnyElement, AppContext, EntityId, Window};

use super::{super::Guard, *};
use crate::plugins::desktop::Host;

#[derive(Default)]
pub(super) struct Calls {
    presses: Cell<usize>,
    drops: RefCell<Vec<String>>,
    puts: RefCell<Vec<String>>,
    changes: RefCell<Vec<Cards>>,
}

struct Probe {
    host: Host,
    calls: Rc<Calls>,
}

impl Calls {
    pub(super) fn observe(self: &Rc<Self>, bridge: &Rc<Bridge>, eyes: Eyes, cx: &mut App) {
        let mut desks = bridge.desktop.borrow_mut();
        let desk = desks.as_mut().unwrap();
        let host = Host(Rc::downgrade(bridge), desk.hidden.clone());
        let probe = Rc::new(Probe { host, calls: self.clone() });
        desk.desktop = cx.new(|cx| Desktop::new(probe, eyes, cx));
    }

    pub(super) fn expect(&self, card: &str, dropped: bool, changed: Option<&Cards>) {
        assert_eq!(self.presses.take(), 1);
        assert_eq!(self.drops.take(), vec![card; usize::from(dropped)]);
        assert_eq!(self.puts.take(), vec![card; usize::from(changed.is_some())]);
        assert_eq!(self.changes.take(), changed.into_iter().cloned().collect::<Vec<_>>());
    }
}

impl DesktopHost for Probe {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement {
        self.host.widget(piece, window, cx)
    }

    fn menu_guard(&self, desktop: EntityId, plugin: &str, widget: &str, listed: bool) -> Option<MenuGuard> {
        self.host.menu_guard(desktop, plugin, widget, listed)
    }

    fn drag_guard(&self, desktop: EntityId, plugin: &str, widget: &str, shown: Option<Standing>) -> Option<Guard> {
        self.calls.presses.set(self.calls.presses.get() + 1);
        let guard = self.host.drag_guard(desktop, plugin, widget, shown)?;
        let calls = self.calls.clone();
        Some(Box::new(move |id, from, to, put| {
            calls.drops.borrow_mut().push(id.to_owned());
            guard(id, from, to, &mut || {
                calls.puts.borrow_mut().push(id.to_owned());
                put()
            });
        }))
    }

    fn told(&self, deed: DesktopDeed, cx: &mut App) {
        if let DesktopDeed::Changed(cards) = &deed {
            self.calls.changes.borrow_mut().push(cards.clone());
        }
        self.host.told(deed, cx);
    }
}
