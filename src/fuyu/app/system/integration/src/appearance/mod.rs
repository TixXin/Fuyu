#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use std::{sync::Arc, time::Duration};

use app_system_base::{
    Result as Reading,
    contract::{BoxFuture, Caller, Failure, Out},
    flow::{Flow, Latest, hold},
    main_thread::MainThread,
    poll::Poller,
    reply::in_background,
};
use fuyu_system_integration::appearance::{Appearance, Look, Theme};

const EVERY: Duration = Duration::from_secs(2);
type Read = Arc<dyn Fn() -> Reading<Look> + Send + Sync>;

pub struct AppearanceService {
    read: Read,
    poller: Poller,
}

impl AppearanceService {
    pub fn new(main: MainThread) -> Self {
        #[cfg(windows)]
        let read: Read = {
            drop(main);
            Arc::new(win::read)
        };
        #[cfg(target_os = "macos")]
        let read: Read = Arc::new(move || mac::read(&main));
        Self {
            read,
            poller: Poller::default(),
        }
    }

    pub fn watch(&self, out: Out<Look>) -> Flow {
        let (read, poller) = (Arc::clone(&self.read), self.poller.clone());
        hold(move || {
            let latest = Latest::new(out);
            Ok(poller.add(Duration::ZERO, move || {
                latest.publish_with(|| read().ok());
                Some(EVERY)
            }))
        })
    }
}

impl Appearance for AppearanceService {
    fn current(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Look, Failure>> {
        let read = Arc::clone(&self.read);
        in_background(move || read())
    }

    fn theme(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Theme, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.theme) })
    }

    fn accent(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<u32>, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.accent) })
    }

    fn locale(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<String, Failure>> {
        Box::pin(async move { Ok(self.current(caller, ()).await?.locale) })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, mpsc};

    use app_system_base::{contract::Parts, flow::begin, oneshot::wait};
    use fuyu_system_integration::appearance::FakeAppearance;

    use super::*;

    #[test]
    fn reads_and_subscriptions_agree_and_follow_accessibility_changes() {
        let fake = Arc::new(FakeAppearance::default());
        let now = Look {
            theme: Theme::Dark,
            accent: Some(123),
            locale: "en-GB".into(),
            ..Look::default()
        };
        fake.set(now.clone());
        let source = Arc::clone(&fake);
        let service = AppearanceService {
            read: Arc::new(move || Ok(wait(source.current(Caller::default(), ())).unwrap())),
            poller: Poller::default(),
        };
        assert!(!service.poller.is_running());
        assert_eq!(
            wait(service.theme(Caller::default(), ())).unwrap(),
            Theme::Dark
        );
        assert_eq!(
            wait(service.accent(Caller::default(), ())).unwrap(),
            Some(123)
        );
        let (send, take) = mpsc::channel();
        let send = Mutex::new(send);
        let out = Out::new(Parts::new(Arc::new(move |data| {
            let _ = send
                .lock()
                .unwrap()
                .send(serde_json::from_slice::<Look>(&data).unwrap());
        })));
        let mut flow = service.watch(out);
        assert!(begin(&mut flow).is_pending());
        let next = || take.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(next(), now);
        let changed = Look {
            reduce_motion: true,
            high_contrast: true,
            ..now
        };
        fake.set(changed.clone());
        assert_eq!(next(), changed);
    }
}
