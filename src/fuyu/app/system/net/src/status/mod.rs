use std::sync::Arc;

use app_system_base::{
    Result,
    flow::{Flow, Latest, hold},
    subscription::Subscription,
};
use fuyu_system_base::Out;
use fuyu_system_net::net::Status;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

pub fn watch_status(out: Out<Status>) -> Flow {
    watch(out, start)
}

fn watch(
    out: Out<Status>,
    start: impl FnOnce(Arc<Latest<Status>>) -> Result<Subscription> + Send + 'static,
) -> Flow {
    hold(move || start(Latest::new(out)))
}

fn start(latest: Arc<Latest<Status>>) -> Result<Subscription> {
    #[cfg(windows)]
    return win::watch(latest);
    #[cfg(target_os = "macos")]
    return mac::watch(latest);
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        drop(latest);
        Err(app_system_base::Error::unsupported(
            "network status unavailable",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_system_base::flow::{Heard, begin};
    use serde_json::json;

    #[test]
    fn a_cost_change_counts_and_the_last_listener_releases_the_monitor() {
        let heard = Heard::default();
        let monitor = Arc::new(());
        let held = Arc::clone(&monitor);
        let mut flow = watch(heard.out(), move |latest| {
            for metered in [Some(false), Some(false), Some(true), None] {
                latest.publish(Status {
                    online: metered.is_some(),
                    metered,
                });
            }
            Ok(Subscription::new(move || drop(held)))
        });
        assert!(begin(&mut flow).is_pending());
        assert_eq!(
            heard.take(),
            [
                json!({"online":true,"metered":false}),
                json!({"online":true,"metered":true}),
                json!({"online":false,"metered":null}),
            ]
        );
        drop(flow);
        assert_eq!(Arc::strong_count(&monitor), 1);
    }
}
