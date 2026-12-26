use fuyu_contracts_agents::{
    agents::{AgentsV1, Key},
    jump::{Goto, Landed, Reach, TerminalsV1},
};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};

use crate::{Act, AgentHistory, Note};

impl AgentHistory {
    pub(crate) fn handle_focus(&mut self, day: String, key: String, cx: &mut Cx<Act>) {
        self.screen.note = None;
        let Some(record) = self.days.get(&day).and_then(|map| map.get(&key)).cloned() else {
            self.screen.note = Some(Note::FocusMiss);
            return;
        };
        let open_key = Key {
            agent: record.provider.clone(),
            id: record.session_id.clone(),
        };
        let has_fallback = record.cwd.as_deref().is_some_and(|c| !c.is_empty())
            || record.title.as_deref().is_some_and(|t| !t.is_empty())
            || !record.link.is_empty();
        let fallback = has_fallback.then(|| Goto {
            agent: record.provider.clone(),
            session: record.session_id.clone(),
            folder: record.cwd.clone().unwrap_or_default(),
            title: record.title.clone().unwrap_or_default(),
            remote: record.is_remote(),
            link: record.link.clone(),
            ..Goto::default()
        });
        let agents = cx.service::<AgentsV1>();
        cx.run(
            async move { agents.open(Caller::default(), open_key).await },
            move |result| Act::Focused(result, fallback),
        );
    }

    pub(crate) fn handle_focused(&mut self, result: Result<Landed, Failure>, fallback: Option<Goto>, cx: &mut Cx<Act>) {
        match result {
            Ok(landed) if landed.reach != Reach::Nowhere => {
                self.screen.note = None;
            }
            Ok(landed) if landed.why.is_some() => {
                self.screen.note = Some(Note::FocusMiss);
            }
            Ok(_) => {
                if let Some(goto) = fallback {
                    let terminals = cx.service::<TerminalsV1>();
                    cx.run(
                        async move { terminals.jump(Caller::default(), goto).await },
                        |result| Act::FallbackFocused(result, true),
                    );
                } else {
                    self.screen.note = Some(Note::FocusMiss);
                }
            }
            Err(failure) if failure.code == Failure::NOT_READY => {
                if let Some(goto) = fallback {
                    let terminals = cx.service::<TerminalsV1>();
                    cx.run(
                        async move { terminals.jump(Caller::default(), goto).await },
                        |result| Act::FallbackFocused(result, false),
                    );
                } else {
                    self.screen.note = Some(Note::FocusFail);
                }
            }
            Err(_) => {
                self.screen.note = Some(Note::FocusFail);
            }
        }
    }

    pub(crate) fn handle_fallback_focused(&mut self, result: Result<Landed, Failure>, agents_answered: bool) {
        match result {
            Ok(landed) if landed.reach != Reach::Nowhere => {
                self.screen.note = None;
            }
            Ok(_) => {
                self.screen.note = Some(Note::FocusMiss);
            }
            Err(failure) if failure.code == Failure::NOT_READY && agents_answered => {
                self.screen.note = Some(Note::FocusMiss);
            }
            Err(_) => {
                self.screen.note = Some(Note::FocusFail);
            }
        }
    }
}
