use std::{collections::BTreeMap, sync::Arc};

use fuyu_api::{Failure, Inbound, SettingsQuery};
use serde_json::Value;

use super::{Ask, Package, Question, Queued, Unit, Waiting, not_ready};

#[cfg(test)]
mod tests;

#[derive(PartialEq, Eq)]
pub(crate) enum OptionCaller {
    Direct,
    Loader,
}

pub(crate) struct OptionRequest {
    pub package: Arc<Package>,
    pub query: SettingsQuery,
    pub caller: OptionCaller,
}

impl OptionRequest {
    fn belongs_to(&self, package: Option<&Arc<Package>>) -> bool {
        package.is_some_and(|now| Arc::ptr_eq(now, &self.package))
    }

    pub(super) fn dependencies_changed(&self, settings: &BTreeMap<String, Value>) -> bool {
        self.query.values.iter().any(|(k, v)| settings.get(k) != Some(v))
    }

    fn check_dependencies(&self, unit: &Unit) -> Result<(), Failure> {
        if self.dependencies_changed(&unit.settings) {
            return Err(Failure::new(Failure::CANCELLED, "settings changed"));
        }
        Ok(())
    }

    pub(super) fn encode(&self, id: u64, unit: &Unit) -> Result<Inbound, Failure> {
        if !self.belongs_to(unit.package.as_ref()) {
            return Err(Failure::new(Failure::PEER_GONE, "the plugin was replaced"));
        }
        self.check_dependencies(unit)?;
        Inbound::settings_options(id, &self.query)
    }
}

impl Unit {
    pub(super) fn admit_options(&mut self, request: &OptionRequest) -> Result<(), Failure> {
        if self.closing || !request.belongs_to(self.package.as_ref()) {
            return Err(not_ready(&self.id, "is not available"));
        }
        request.check_dependencies(self)?;
        if request.caller == OptionCaller::Direct {
            self.cancel_options(|old| {
                old.caller == OptionCaller::Direct && Arc::ptr_eq(&old.package, &request.package)
                    && old.query.key == request.query.key
            });
        }
        Ok(())
    }

    fn refuse_queued_options(&mut self, stale: impl Fn(&OptionRequest) -> bool, failure: &Failure) {
        for queued in std::mem::take(&mut self.queue) {
            if let Queued::Ask(Ask { question: Question::SettingsOptions(request), .. }) = &queued
                && stale(request)
            {
                queued.refuse(failure);
            } else {
                self.queue.push_back(queued);
            }
        }
    }

    pub(super) fn discard_replaced_options(&mut self) {
        let active = self.package.clone();
        self.refuse_queued_options(
            |request| !request.belongs_to(active.as_ref()),
            &Failure::new(Failure::PEER_GONE, "the plugin was replaced"),
        );
    }

    pub(super) fn cancel_options(&mut self, stale: impl Fn(&OptionRequest) -> bool) {
        let cancelled = Failure::new(Failure::CANCELLED, "settings query superseded");
        self.refuse_queued_options(&stale, &cancelled);
        let sent: Vec<_> = self.waiting.iter().filter_map(|(&id, waiting)| match waiting {
            Waiting::Ask { options: Some(request), .. } if stale(request) => Some(id),
            _ => None,
        }).collect();
        for id in sent {
            if let Some(Waiting::Ask { reply, .. }) = self.waiting.remove(&id) {
                let _ = reply.send(Err(cancelled.clone()));
                self.say(&Inbound::Cancel { id });
            }
        }
    }
}
