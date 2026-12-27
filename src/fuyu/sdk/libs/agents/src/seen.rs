use fuyu_contracts_agents::{
    Status,
    agents::{Agents as _, AgentsV1, Key},
    harness::{Harness as _, HarnessV1},
    jump::{Sessions, Terminals as _, TerminalsV1},
};
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_desktop::windows::{Window, WindowsV1};

use crate::map;
use crate::{
    crew,
    desk::{Act, Desk},
    harness::Harness,
    jumps::target,
};

const REPLY: usize = 200;

pub fn ending(reply: &str) -> String {
    let reply = reply.trim_end();
    let skip = reply.chars().count().saturating_sub(REPLY);
    reply.chars().skip(skip).collect()
}

impl<H: Harness> Desk<H> {
    pub(crate) fn prune(&mut self) {
        let sessions = &self.sessions;
        self.replies.retain(|id, _| sessions.iter().any(|one| one.id == id));
        self.unseen.retain(|id| {
            let waits = |status: &Status| matches!(status, Status::Done | Status::Failed | Status::Waiting);
            sessions.iter().any(|one| one.id == *id && waits(&one.status))
        });
    }

    pub(crate) fn saw(&mut self, id: &str, cx: &mut Cx<Act>) {
        if !map::take(&mut self.unseen, id) {
            return;
        }
        let its = self.sessions.iter().find(|one| one.id == id).map(|one| one.agent.clone());
        let agent = its.filter(|agent| !agent.is_empty()).unwrap_or_else(|| H::AGENT.to_owned());
        let key = Key::new(agent, id.to_owned());
        let harness = cx.client::<HarnessV1>();
        cx.send(async move {
            let _ = harness.seen(Caller::default(), vec![key].into()).await;
            Ok(())
        });
    }

    pub(crate) fn watch_front(&mut self, cx: &mut Cx<Act>) {
        match self.watching.take() {
            Some(watch) if self.unseen.is_empty() => {
                cx.unwatch(watch);
                self.front = None;
            }
            None if !self.unseen.is_empty() => {
                let front = |window: Option<Window>| Act::Front(window.map(|one| one.id));
                self.watching = Some(cx.watch(WindowsV1::front(), (), front));
            }
            kept => self.watching = kept,
        }
    }

    pub(crate) fn front_changed(&mut self, window: Option<u64>, cx: &mut Cx<Act>) {
        if window == self.front {
            return;
        }
        self.front = window;
        if window.is_some() && !self.unseen.is_empty() {
            self.look(None, cx);
        }
    }

    pub(crate) fn look(&mut self, finished: Option<String>, cx: &mut Cx<Act>) {
        let all = &self.sessions;
        let in_parent_tab = |one: &fuyu_contracts_agents::Session| {
            !one.parent_id.is_empty()
                && one.turn_ms == 0
                && !one.host.is_empty()
                && all.iter().any(|parent| parent.id == one.parent_id && parent.host == one.host)
        };
        let asked = self.sessions.iter().filter(|one| {
            !one.remote
                && !in_parent_tab(one)
                && (!one.ended || self.unseen.contains(&one.id) || finished.as_ref() == Some(&one.id))
        });
        let mut sessions: Vec<_> = asked.filter_map(|one| self.goto(&one.id)).collect();
        let (agents, terminals) = (cx.client::<AgentsV1>(), cx.client::<TerminalsV1>());
        let mine = crew::agents::<H>();
        cx.run(
            async move {
                let others = agents.sessions(Caller::default(), ()).await.unwrap_or_default();
                let in_other_parent = |one: &fuyu_contracts_agents::Session| {
                    !one.parent_id.is_empty()
                        && !one.host.is_empty()
                        && others
                            .iter()
                            .any(|parent| parent.agent == one.agent && parent.id == one.parent_id && parent.host == one.host)
                };
                let others = others.iter().filter(|one| !mine.contains(&one.agent.as_str()) && !one.ended && !one.remote && !in_other_parent(one));
                sessions.extend(others.map(target));
                let front = terminals.in_front(Caller::default(), Sessions::new(sessions)).await.unwrap_or_default();
                <[String; 1]>::try_from(front).ok().map(|[only]| only)
            },
            move |front| Act::Looked { front },
        );
    }

    pub(crate) fn looked(&mut self, front: Option<String>, cx: &mut Cx<Act>) {
        if let Some(front) = &front {
            self.saw(front, cx);
        }
    }
}
