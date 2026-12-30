use fuyu_contracts_agents::harness::{HarnessV1, Rules};
use fuyu_contracts_plugins::own_settings::{OwnSettingsV1, Patch};
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use serde_json::Value;

use crate::{Act, Agents};

const SETTING: &str = "approveOnIsland";
const OLD_KEY: &str = "fuyu-agent-approval";
const OLD_RAN: &str = "fuyu-settings";

async fn carried(legacy: &dyn Legacy) -> Option<bool> {
    let wanted = Wanted::new(vec![OLD_KEY.to_owned(), OLD_RAN.to_owned()]);
    let old = legacy.settings(Caller::default(), wanted).await.ok()?;
    if let Some(saved) = old.values.get(OLD_KEY) {
        return Some(serde_json::from_str::<Value>(saved).is_ok_and(|saved| saved["onIsland"] == true));
    }
    if !old.complete {
        return None;
    }
    if old.values.contains_key(OLD_RAN) {
        return Some(false);
    }
    let home = legacy.home(Caller::default(), ()).await.ok()?;
    Some(home.path.is_none())
}

impl Agents {
    pub(crate) fn carry_rule(&mut self, cx: &mut Cx<Act>) {
        if self.carried {
            return self.tell_rules(cx);
        }
        let (legacy, own) = (cx.service::<LegacyV1>(), cx.service::<OwnSettingsV1>());
        let off = Patch::new().put(cx.settings(), SETTING, false);
        cx.run(
            async move {
                match carried(&*legacy).await? {
                    true => Some(true),
                    false => own.patch(Caller::default(), off).await.is_ok().then_some(false),
                }
            },
            Act::Carried,
        );
    }

    pub(crate) fn rule_carried(&mut self, on: Option<bool>, cx: &mut Cx<Act>) {
        match on {
            Some(on) => {
                self.carried = true;
                cx.publish(HarnessV1::rules(), &Rules::new(on));
            }
            None => cx.publish(HarnessV1::rules(), &Rules::new(false)),
        }
    }

    pub(crate) fn tell_rules(&self, cx: &mut Cx<Act>) {
        if self.carried {
            let on = cx.setting::<Option<bool>>(SETTING).unwrap_or(true);
            cx.publish(HarnessV1::rules(), &Rules::new(on));
        }
    }
}
