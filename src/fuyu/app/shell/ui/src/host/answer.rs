use std::sync::Arc;

use app_shell_core::arbiter::banner::Banner;
use futures::channel::oneshot;

use super::Host;

#[derive(Clone, PartialEq, Eq)]
pub struct AnswerCard {
    plugin: String,
    id: String,
    revision: u64,
}

impl AnswerCard {
    pub fn new(host: &dyn Host, banner: &Banner) -> Option<Self> {
        if banner.revision == 0 || !banner.is_request() || !host.plugin_banner(&banner.plugin) {
            return None;
        }
        Some(Self {
            plugin: banner.plugin.clone(),
            id: banner.id.clone(),
            revision: banner.revision,
        })
    }

    pub fn plugin(&self) -> &str {
        &self.plugin
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn matches(&self, banner: &Banner) -> bool {
        banner.revision == self.revision && banner.is(&self.plugin, &self.id) && banner.is_request()
    }
}

#[derive(Clone)]
pub struct AnswerDisplay(Arc<()>);

impl AnswerDisplay {
    pub fn new() -> Self {
        Self(Arc::new(()))
    }
}

impl Default for AnswerDisplay {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for AnswerDisplay {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for AnswerDisplay {}

struct Submission {
    card: AnswerCard,
    display: AnswerDisplay,
    serial: u64,
    index: usize,
    action: String,
}

#[derive(Clone)]
pub struct AnswerRequest(Arc<Submission>);

impl PartialEq for AnswerRequest {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for AnswerRequest {}

impl AnswerRequest {
    pub fn card(&self) -> &AnswerCard {
        &self.0.card
    }

    pub fn display(&self) -> &AnswerDisplay {
        &self.0.display
    }

    pub fn serial(&self) -> u64 {
        self.0.serial
    }

    pub fn index(&self) -> usize {
        self.0.index
    }

    pub fn action(&self) -> &str {
        &self.0.action
    }

    pub fn same_operation(&self, other: &Self) -> bool {
        self.card() == other.card() && self.index() == other.index() && self.action() == other.action()
    }

    pub fn matches_display(&self, banner: &Banner, serial: u64, display: &AnswerDisplay) -> bool {
        self.display() == display && self.serial() == serial && self.card().matches(banner)
            && banner.buttons.get(self.index()).is_some_and(|button| button.action == self.action())
    }

    pub fn receipt(&self, outcome: AnswerOutcome) -> AnswerReceipt {
        AnswerReceipt { request: self.clone(), outcome }
    }

    pub fn pending(&self) -> (oneshot::Sender<AnswerReceipt>, AnswerReply) {
        let (send, receive) = oneshot::channel();
        let wait = AnswerWait { request: self.clone(), receive };
        (send, AnswerReply::Pending(wait))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerOutcome {
    NotQueued,
    Unknown,
    Queued,
    Stale,
}

#[must_use]
pub enum AnswerReply {
    Unsupported,
    Ready(AnswerReceipt),
    Pending(AnswerWait),
}

#[must_use]
pub struct AnswerWait {
    request: AnswerRequest,
    receive: oneshot::Receiver<AnswerReceipt>,
}

impl AnswerWait {
    pub fn request(&self) -> &AnswerRequest {
        &self.request
    }

    pub async fn wait(self) -> AnswerReceipt {
        match self.receive.await {
            Ok(receipt) if receipt.request == self.request => receipt,
            _ => self.request.receipt(AnswerOutcome::Unknown),
        }
    }
}

#[derive(Clone)]
#[must_use]
pub struct AnswerReceipt {
    request: AnswerRequest,
    outcome: AnswerOutcome,
}

impl AnswerReceipt {
    pub fn request(&self) -> &AnswerRequest {
        &self.request
    }

    pub fn outcome(&self) -> AnswerOutcome {
        self.outcome
    }
}

pub struct AnswerState {
    card: AnswerCard,
    request: Option<AnswerRequest>,
    outcome: Option<AnswerOutcome>,
}

impl AnswerState {
    pub fn new(card: AnswerCard) -> Self {
        Self { card, request: None, outcome: None }
    }

    pub fn card(&self) -> &AnswerCard {
        &self.card
    }

    pub fn request(&self) -> Option<&AnswerRequest> {
        self.request.as_ref()
    }

    pub fn outcome(&self) -> Option<AnswerOutcome> {
        self.outcome
    }

    pub fn can_submit(&self) -> bool {
        self.request.is_none() || self.outcome == Some(AnswerOutcome::NotQueued)
    }

    pub fn begin(
        &mut self,
        banner: &Banner,
        serial: u64,
        display: &AnswerDisplay,
        index: usize,
        action: &str,
    ) -> Option<AnswerRequest> {
        if !self.can_submit() || !self.card.matches(banner) {
            return None;
        }
        let button = banner.buttons.get(index)?;
        if button.disabled || button.busy || button.action.is_empty() || button.action != action {
            return None;
        }
        let request = AnswerRequest(Arc::new(Submission {
            card: self.card.clone(),
            display: display.clone(),
            serial,
            index,
            action: button.action.clone(),
        }));
        self.request = Some(request.clone());
        self.outcome = None;
        Some(request)
    }

    pub fn record(&mut self, receipt: &AnswerReceipt) -> Option<AnswerOutcome> {
        if self.request() != Some(receipt.request())
            || self.outcome == Some(receipt.outcome())
            || !matches!(self.outcome, None | Some(AnswerOutcome::Unknown))
        {
            return None;
        }
        self.outcome = Some(receipt.outcome());
        self.outcome
    }
}
