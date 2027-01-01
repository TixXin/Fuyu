use std::sync::atomic::Ordering;

use fuyu_api::Failure;
use tokio::{sync::oneshot, time::{Instant, timeout_at}};

use crate::{Kernel, OpenTarget, shared::CancelOnDrop, unit::SettingsAction, within::within};

impl Kernel {
    pub fn bar_gesture(
        &self, plugin: &str, command: &str,
    ) -> Result<impl Future<Output = Result<Option<OpenTarget>, Failure>> + Send + use<>, Failure> {
        let pressed = Instant::now();
        let ticket = self.0.tickets.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        let (action, unit) = SettingsAction::post_gesture(&self.0, plugin, command, pressed, ticket, reply)?;
        let mut cancel = CancelOnDrop::new(unit, ticket);
        let deadline = pressed + self.0.limits.ask;
        let waiting = within(&self.0.runtime, async move { timeout_at(deadline, answer).await });
        let kernel = self.downgrade();
        let plugin = plugin.to_owned();
        Ok(async move {
            let answer = waiting.await.map_err(|_| Failure::new(Failure::TIMEOUT, "the gesture timed out"))?;
            cancel.answered();
            let window = action.gesture_result(answer.map_err(|_| SettingsAction::stale())?)?;
            let kernel = kernel.upgrade().ok_or_else(SettingsAction::stale)?;
            action.target(&kernel.0, &plugin)?;
            Ok(window)
        })
    }
}
