use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, OnceLock, Weak},
};

use app_kernel::{Kernel, Package};
use app_system_base::blob::Blobs;
use fuyu_contracts_plugins::intents::{
    Answered, Choices, Dispatch, Find, Intents, Kind, Payload, Receipt, Target,
};
pub(super) use fuyu_contracts_plugins::intents::IntentsV1;
use fuyu_system_base::{Caller, Failure};
use serde_json::Value;

use super::{Answer, Desk};

#[cfg(test)]
mod tests;

pub(super) struct Delivery {
    desk: Arc<Desk>,
    blobs: Option<Blobs>,
    offers: Mutex<Offers>,
}

impl Delivery {
    pub(super) fn new(desk: Arc<Desk>, blobs: Option<Blobs>) -> Self {
        Self { desk, blobs, offers: Mutex::default() }
    }

    fn offers(&self) -> MutexGuard<'_, Offers> {
        self.offers.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn forget(&self, plugin: &str) {
        self.offers().forget(plugin);
    }
}

struct Offer {
    ticket: u64,
    owner: String,
    source: Option<Weak<Package>>,
    receivers: HashMap<Arc<str>, Weak<Package>>,
    answering: bool,
}

#[derive(Default)]
struct Offers {
    choices: Choices,
    pending: VecDeque<Offer>,
    active: HashMap<String, Arc<()>>,
}

struct Selected {
    receipt: Receipt,
    kind: Kind,
    source: Option<Weak<Package>>,
    package: Weak<Package>,
    sender: Weak<()>,
    receiver: Weak<()>,
}

impl Offers {
    fn forget(&mut self, plugin: &str) {
        self.choices.forget(plugin);
        self.active.remove(plugin);
        self.pending.retain_mut(|offer| {
            offer.receivers.remove(plugin);
            offer.owner != plugin && !offer.receivers.is_empty()
        });
    }

    fn find(&mut self, kernel: &Kernel, caller: &Caller, query: Find, chars: Option<usize>) -> Vec<Target> {
        let owner = caller.plugin().unwrap_or_default();
        let locale = kernel.locale();
        let mut receivers = HashMap::new();
        let mut source = None;
        let mut targets = Vec::new();
        for package in kernel.receiver_packages() {
            if &*package.id == owner {
                source = Some(Arc::downgrade(&package));
            }
            if caller.path.contains(&package.id) {
                continue;
            }
            for command in &package.manifest.commands {
                let answers = command.extra.get("answers").and_then(Value::as_bool).unwrap_or(false);
                let longest = command.extra.get("max_chars").and_then(Value::as_u64);
                let too_long = chars.zip(longest).is_some_and(|(has, most)| has as u64 > most);
                if command.accepts.iter().any(|item| item == query.kind.name()) && answers == chars.is_some() && !too_long {
                    receivers.insert(Arc::clone(&package.id), Arc::downgrade(&package));
                    targets.push(Target {
                        plugin: package.id.to_string(),
                        command: command.id.clone(),
                        title: command.title.get(&locale).to_owned(),
                        ticket: 0,
                    });
                }
            }
        }
        let targets = self.choices.offer(owner, query, targets);
        let Some(first) = targets.first() else { return targets };
        if self.pending.iter().filter(|offer| offer.owner == owner).count() >= 32
            && let Some(at) = self.pending.iter().position(|offer| offer.owner == owner)
        {
            self.pending.remove(at);
        }
        self.pending.push_back(Offer {
            ticket: first.ticket,
            owner: owner.to_owned(),
            source,
            receivers,
            answering: chars.is_some(),
        });
        targets
    }

    fn take(&mut self, owner: &str, request: &Dispatch, answering: bool) -> Result<Selected, Failure> {
        let chosen = self.choices.take(owner, request);
        if let Err(error) = &chosen && error.is(Failure::BAD_PARAMS) {
            return Err(error.clone());
        }
        let offer = self.pending.iter()
            .position(|offer| offer.owner == owner && offer.ticket == request.target.ticket)
            .and_then(|at| self.pending.remove(at));
        let (receipt, kind) = chosen?;
        let expired = || Failure::new(Failure::PEER_GONE, "expired choice");
        let mut offer = offer.ok_or_else(expired)?;
        if offer.answering != answering {
            return Err(Failure::new(Failure::BAD_PARAMS, "dispatch and call take different choices"));
        }
        let package = offer.receivers.remove(receipt.plugin.as_str()).ok_or_else(expired)?;
        self.active.retain(|_, marker| Arc::weak_count(marker) != 0);
        let sender = Arc::downgrade(self.active.entry(offer.owner).or_default());
        let receiver = Arc::downgrade(self.active.entry(receipt.plugin.clone()).or_default());
        Ok(Selected { receipt, kind, source: offer.source, package, sender, receiver })
    }
}

impl Delivery {
    async fn transfer(&self, caller: Caller, request: Dispatch, answering: bool) -> Result<(Receipt, Option<Vec<u8>>), Failure> {
        let kernel = self.desk.kernel()?;
        let owner = caller.plugin().unwrap_or_default();
        let Selected { receipt, kind, source, package, sender, receiver } =
            self.offers().take(owner, &request, answering)?;
        let input = serde_json::to_value(&request.payload)
            .map_err(|e| Failure::new(Failure::BAD_PARAMS, e.to_string()))?;
        let image = match request.payload {
            Payload::Image(id) => Some((self.blobs.clone(), owner.to_owned(), id, receipt.plugin.clone())),
            _ => None,
        };
        let loan = Arc::new(OnceLock::new());
        let keep = Arc::clone(&loan);
        let prepare = move || {
            if sender.strong_count() == 0 || receiver.strong_count() == 0 {
                return Err(Failure::new(Failure::PEER_GONE, "expired choice"));
            }
            if let Some((blobs, owner, id, plugin)) = &image {
                let blobs = blobs.as_ref().ok_or_else(|| Failure::new(Failure::NOT_READY, "blob/v1"))?;
                let _ = keep.set(blobs.lend_for_command(owner, *id, plugin).map_err(Failure::from)?);
            }
            Ok(())
        };
        let target = (receipt.plugin.as_str(), package);
        let (command, kind, from) = (receipt.command.as_str(), kind.name(), (caller, source));
        let answer = if answering {
            Some(kernel.dispatch_answered(target, command, kind, input, from, prepare).await?)
        } else {
            kernel.dispatch(target, command, kind, input, from, prepare).await?;
            None
        };
        Ok((receipt, answer))
    }
}

impl Intents for Delivery {
    fn find(&self, caller: Caller, query: Find) -> Answer<'_, Vec<Target>> {
        Box::pin(async move {
            query.check()?;
            let kernel = self.desk.kernel()?;
            Ok(self.offers().find(&kernel, &caller, query, None))
        })
    }

    fn answering(&self, caller: Caller, payload: Payload) -> Answer<'_, Vec<Target>> {
        Box::pin(async move {
            let query = payload.query()?;
            let chars = match &payload {
                Payload::Text(text) | Payload::Url(text) => text.chars().count(),
                _ => 0,
            };
            let kernel = self.desk.kernel()?;
            Ok(self.offers().find(&kernel, &caller, query, Some(chars)))
        })
    }

    fn dispatch(&self, caller: Caller, request: Dispatch) -> Answer<'_, Receipt> {
        Box::pin(async move { Ok(self.transfer(caller, request, false).await?.0) })
    }

    fn call(&self, caller: Caller, request: Dispatch) -> Answer<'_, Answered> {
        Box::pin(async move {
            let (receipt, answer) = self.transfer(caller, request, true).await?;
            let text = serde_json::from_slice::<Option<String>>(&answer.unwrap_or_default())
                .map_err(|_| Failure::new(Failure::BAD_PARAMS, "the answer is not text"))?
                .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "the command gave no text"))?;
            Ok(Answered { plugin: receipt.plugin, command: receipt.command, text })
        })
    }
}
