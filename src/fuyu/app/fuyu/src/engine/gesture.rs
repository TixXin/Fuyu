use super::{Engine, Event, Kernel, Ordering, PoisonError, UnboundedSender, island_keys};

#[cfg(test)]
mod tests;

impl Engine {
    pub(crate) fn bar_gesture(&self, plugin: &str, command: &str) {
        if plugin == island_keys::OWNER {
            return self.press(plugin, command);
        }
        if self.closed.load(Ordering::SeqCst) { return; }
        let request = dispatch(&self.kernel, &self.events, plugin, command);
        if let Some(runtime) = &*self.runtime.lock().unwrap_or_else(PoisonError::into_inner) {
            runtime.spawn(request);
        }
    }
}

fn dispatch(
    kernel: &Kernel, events: &UnboundedSender<Event>, plugin: &str, command: &str,
) -> impl Future<Output = ()> + Send + use<> {
    let request = kernel.bar_gesture(plugin, command);
    let (plugin, command, events) = (plugin.to_owned(), command.to_owned(), events.clone());
    async move {
        let waiting = match request {
            Ok(waiting) => waiting,
            Err(error) => return log::warn!("bar gesture for {command} of {plugin} not queued: {}", error.code),
        };
        match waiting.await {
            Ok(Some(target)) if !target.action_expired() => {
                drop(events.unbounded_send(Event::GesturePopup { plugin, target }));
            }
            Ok(_) => {}
            Err(error) => log::warn!("bar gesture for {command} of {plugin} failed: {}", error.code),
        }
    }
}
