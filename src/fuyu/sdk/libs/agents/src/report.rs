use fuyu_contracts_agents::harness::HarnessV1;
use fuyu_plugin::{Cx, api::Caller};

use crate::{
    desk::{Act, Desk},
    harness::Harness,
};

impl<H: Harness> Desk<H> {
    pub(crate) fn report(&mut self, cx: &mut Cx<Act>) {
        if self.sent.as_ref() == Some(&self.sessions) {
            return;
        }
        self.sent = Some(self.sessions.clone());
        let (sessions, list) = (cx.service::<HarnessV1>(), self.sessions.clone());
        cx.send(async move {
            let _ = sessions.put(Caller::default(), list).await;
            Ok(())
        });
    }
}
