use fuyu_contracts_agents::{
    Session,
    agents::Key,
    jump::{Sessions, TerminalsV1},
};
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, service};
use serde::{Deserialize, Serialize};

use crate::{Act, Agents, jump};

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FrontWindow {
    id: u64,
    title: String,
}

service! {
    pub trait Windows as WindowsV1 = "windows/v1" {
        state front -> Option<FrontWindow>;
    }
}

fn in_parent_window(one: &Session, all: &[Session]) -> bool {
    !one.parent_id.is_empty()
        && !one.host.is_empty()
        && all.iter().any(|parent| parent.agent == one.agent && parent.id == one.parent_id && parent.host == one.host)
}

impl Agents {
    pub(crate) fn watch_front(&mut self, cx: &mut Cx<Act>) {
        let unseen = self.sent.as_deref().is_some_and(|known| known.iter().any(|one| !one.remote && one.unseen));
        match self.watching.take() {
            Some(watch) if !unseen => {
                cx.unwatch(watch);
                self.front = None;
            }
            None if unseen => {
                self.watching = Some(cx.watch(WindowsV1::front(), (), |window| {
                    Act::Front(window.map(|one: FrontWindow| (one.id, one.title)))
                }));
            }
            kept => self.watching = kept,
        }
    }

    pub(crate) fn front_changed(&mut self, window: Option<(u64, String)>, cx: &mut Cx<Act>) {
        if window == self.front {
            return;
        }
        self.front = window;
        let Some(known) = self.sent.as_deref().filter(|_| self.front.is_some()) else { return };
        if !known.iter().any(|one| !one.remote && one.unseen) {
            return;
        }
        let asked: Vec<&Session> =
            known.iter().filter(|one| !one.remote && (!one.ended || one.unseen) && !in_parent_window(one, known)).collect();
        if asked.is_empty() {
            return;
        }
        let keys: Vec<Key> = asked.iter().map(|one| Key { agent: one.agent.clone(), id: one.id.clone() }).collect();
        let sessions = asked.into_iter().map(jump::goto).collect();
        let terminals = cx.service::<TerminalsV1>();
        cx.run(
            async move { terminals.in_front(Caller::default(), Sessions { sessions }).await.unwrap_or_default() },
            move |front| Act::InFront(keys.clone(), front),
        );
    }

    pub(crate) fn in_front(&mut self, asked: Vec<Key>, front: Vec<String>, cx: &mut Cx<Act>) {
        let Some(only) = front.first().filter(|first| front.iter().all(|one| one == *first)) else { return };
        let mut matched = asked.into_iter().filter(|key| key.id == *only);
        let (Some(chosen), None) = (matched.next(), matched.next()) else { return };
        self.book.see(&chosen);
        let known = self.sent.as_deref().unwrap_or_default();
        let found = known.iter().find(|one| one.agent == chosen.agent && one.id == chosen.id);
        if let Some(parent) = found.filter(|one| !one.host.is_empty()) {
            for child in known {
                let its = child.agent == parent.agent && child.parent_id == parent.id && child.host == parent.host;
                if its && child.unseen {
                    self.book.see(&Key { agent: child.agent.clone(), id: child.id.clone() });
                }
            }
        }
        self.refresh(cx);
    }
}
