use std::rc::Rc;

use app_kernel::{PluginRecord, PluginState};
use gpui::App;

use super::Request;
use crate::{Source, Target};

pub struct CheckedVisit {
    pub(crate) target: Target,
    pub(crate) owner: PluginState,
    request: Option<Rc<Request>>,
    current: Box<dyn Fn(&App) -> bool>,
}

impl CheckedVisit {
    pub fn new(target: Target, owner: PluginState, current: impl Fn(&App) -> bool + 'static) -> Self {
        Self { target, owner, request: None, current: Box::new(current) }
    }

    pub fn with_request(mut self, request: Rc<Request>) -> Self {
        self.request = Some(request);
        self
    }

    pub(crate) fn valid(&self, plugin: &str, source: &dyn Source, cx: &App) -> bool {
        if let Some(request) = &self.request
            && (!matches!(&self.target, Target::Plugin(_))
                || request.target().identity.plugin != plugin
                || request.check(cx).is_err())
        {
            return false;
        }
        if !(self.current)(cx) {
            return false;
        }
        let Some(mut states) = source.plugin_states() else { return false };
        let Some(PluginRecord::Installed(now)) = states.remove(plugin) else { return false };
        self.owner.runtime == now.runtime && self.owner.same_package(&now) == Some(true)
            && self.request.as_ref().is_none_or(|request| request.session.is_current())
    }
}
