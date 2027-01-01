use fuyu_contracts_agents::{Session, harness::HarnessV1};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_relay::Vouch;

use crate::services::{Relay, RelayV1};
use crate::{Act, Agents, serve};

const MOST_AGENTS: usize = 32;

async fn may(relay: &dyn Relay, plugin: &str, agent: &str) -> Result<bool, Failure> {
    let asked = Vouch::new(agent.to_owned(), plugin.to_owned());
    relay.vouch(Default::default(), asked).await
}

pub async fn keep_vouched(
    relay: &dyn Relay,
    plugin: &str,
    sessions: &mut Vec<Session>,
) -> Result<(), Failure> {
    let mut agents: Vec<String> = Vec::new();
    for session in sessions.iter() {
        if !agents.contains(&session.agent) {
            agents.push(session.agent.clone());
        }
    }
    let mut kept = Vec::new();
    for agent in agents.into_iter().take(MOST_AGENTS) {
        if agent.is_empty() || may(relay, plugin, &agent).await? {
            kept.push(agent);
        }
    }
    sessions.retain(|session| kept.contains(&session.agent));
    Ok(())
}

impl Agents {
    pub(crate) fn holders_changed(&mut self, cx: &mut Cx<Act>) {
        serve::lock(&self.shared).choices += 1;
        self.recheck(cx);
    }

    pub(crate) fn recheck(&self, cx: &mut Cx<Act>) {
        let reported = self.book.reported();
        let relay = cx.service::<RelayV1>();
        let ask = async move {
            let mut refused = Vec::new();
            for (plugin, agent) in reported {
                if matches!(may(&*relay, &plugin, &agent).await, Ok(false)) {
                    refused.push((plugin, agent));
                }
            }
            refused
        };
        cx.run(ask, Act::Vouched);
    }

    pub(crate) fn vouched(&mut self, refused: &[(String, String)], cx: &mut Cx<Act>) {
        self.book.withdraw(refused);
        cx.publish(HarnessV1::wanted(), &());
        self.refresh(cx);
    }
}
