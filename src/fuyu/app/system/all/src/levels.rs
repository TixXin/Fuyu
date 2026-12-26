use std::{
    io,
    sync::{
        Arc, OnceLock,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};

use app_system_base::contract::Parts;
use app_system_integration::Shell;

#[derive(Clone, Default)]
pub struct Levels(Arc<OnceLock<SyncSender<()>>>);

impl Levels {
    pub fn hide_with(&self, shell: Shell) -> io::Result<()> {
        self.tell(move || shell.level_changed())
    }

    fn tell(&self, told: impl Fn() + Send + 'static) -> io::Result<()> {
        let (wake, woken) = sync_channel(1);
        thread::Builder::new()
            .name("levels".into())
            .spawn(move || {
                while woken.recv().is_ok() {
                    told();
                }
            })?;
        drop(self.0.set(wake));
        Ok(())
    }

    pub(crate) fn heard(&self, parts: Parts) -> Parts {
        let levels = self.clone();
        Parts::new(Arc::new(move |body| {
            parts.give(body);
            if let Some(wake) = levels.0.get() {
                let _ = wake.try_send(());
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Mutex, mpsc},
        time::Duration,
    };

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    #[test]
    fn every_change_is_passed_on_and_then_told() {
        let levels = Levels::default();
        let given = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&given);
        let heard = levels.heard(Parts::new(Arc::new(move |body| {
            into.lock().unwrap().push(body);
        })));
        heard.give(b"before".to_vec());

        let (told, hears) = mpsc::channel();
        levels.tell(move || told.send(()).unwrap_or_default()).unwrap();
        assert!(hears.try_recv().is_err());
        for body in [b"one", b"two"] {
            heard.give(body.to_vec());
            hears.recv_timeout(LONG).unwrap();
        }
        assert_eq!(*given.lock().unwrap(), [b"before".to_vec(), b"one".to_vec(), b"two".to_vec()]);
    }

    #[test]
    fn a_slow_answer_never_holds_the_change_up() {
        let levels = Levels::default();
        let (release, held) = mpsc::channel::<()>();
        levels.tell(move || held.recv_timeout(LONG).unwrap_or_default()).unwrap();
        let heard = levels.heard(Parts::default());
        for _ in 0..100 {
            heard.give(Vec::new());
        }
        drop(release);
    }
}
