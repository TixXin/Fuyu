use std::sync::{
    MutexGuard, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use app_system_base::{
    contract::{Caller, Failure},
    oneshot::wait,
    trace::silent,
};
use fuyu_system_integration::notify::Notify;

use super::*;

struct Fake {
    access: Mutex<Access>,
    answer: Access,
    asked: AtomicUsize,
    wait: AtomicBool,
}

impl Fake {
    fn new(access: Access, answer: Access) -> Arc<Self> {
        Arc::new(Self {
            access: Mutex::new(access),
            answer,
            asked: AtomicUsize::new(0),
            wait: AtomicBool::new(false),
        })
    }

    fn now(&self) -> MutexGuard<'_, Access> {
        self.access.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answered(&self) -> Access {
        self.asked.fetch_add(1, Ordering::SeqCst);
        until(|| !self.wait.load(Ordering::SeqCst));
        *self.now() = self.answer;
        self.answer
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Center for Fake {
    fn access(&self) -> Result<Access> {
        Ok(*self.now())
    }

    fn ask(&self) -> Result<Access> {
        Ok(self.answered())
    }

    fn look(&self, _: &mut dyn FnMut(&dyn Shown)) -> Result<()> {
        Ok(())
    }
}

impl Dock for Fake {
    fn access(&self) -> Access {
        *self.now()
    }

    fn ask(&self) -> Result<Access> {
        Ok(self.answered())
    }

    fn path(&self, _: &str) -> Option<String> {
        None
    }

    fn is_running(&self, _: &str) -> bool {
        false
    }

    fn icons(&self, _: &dyn Fn(&str) -> bool) -> Option<Vec<Icon>> {
        None
    }
}

fn windows(fake: &Arc<Fake>) -> NotifyService {
    NotifyService(Arc::new(Notifications::new(
        Some(fake.clone()),
        None,
        silent(),
    )))
}

fn by_user() -> Caller {
    Caller {
        by_user: true,
        ..Caller::default()
    }
}

fn code<T>(result: std::result::Result<T, Failure>) -> Option<String> {
    result.err().map(|failure| failure.code)
}

#[test]
fn looking_at_the_permission_never_asks() {
    let fake = Fake::new(Access::Undecided, Access::Allowed);
    let service = windows(&fake);
    let allowed = wait(service.access(by_user(), ())).unwrap();
    assert_eq!(allowed.others, Access::Undecided);
    assert_eq!(allowed.badges, Access::Unsupported);
    assert_eq!(wait(service.senders(by_user(), ())).unwrap(), []);
    assert_eq!(fake.asked(), 0);
}

#[test]
fn only_the_user_makes_the_system_ask_and_only_once() {
    let fake = Fake::new(Access::Undecided, Access::Denied);
    let service = windows(&fake);
    let alone = wait(service.ask(Caller::default(), ()));
    assert_eq!(code(alone).as_deref(), Some("unsupported"));
    assert_eq!(fake.asked(), 0);
    let answer = wait(service.ask(by_user(), ())).unwrap();
    assert_eq!((answer.others, fake.asked()), (Access::Denied, 1));
    let again = wait(service.ask(by_user(), ())).unwrap();
    assert_eq!((again.others, fake.asked()), (Access::Denied, 1));
}

#[test]
fn a_second_question_is_refused_while_the_first_is_open() {
    let fake = Fake::new(Access::Undecided, Access::Allowed);
    fake.wait.store(true, Ordering::SeqCst);
    let service = windows(&fake);
    let open = service.ask(by_user(), ());
    until(|| fake.asked() == 1);
    let second = wait(service.ask(by_user(), ()));
    assert_eq!(code(second).as_deref(), Some("busy"));
    fake.wait.store(false, Ordering::SeqCst);
    assert_eq!(wait(open).unwrap().others, Access::Allowed);
}

#[test]
fn a_mac_can_ask_again_after_a_no_but_not_once_it_is_allowed() {
    let fake = Fake::new(Access::Denied, Access::Allowed);
    let service = NotifyService(Arc::new(Notifications::new(
        None,
        Some(fake.clone()),
        silent(),
    )));
    let answer = wait(service.ask(by_user(), ())).unwrap();
    assert_eq!(answer.others, Access::Unsupported);
    assert_eq!((answer.badges, fake.asked()), (Access::Allowed, 1));
    wait(service.ask(by_user(), ())).unwrap();
    assert_eq!(fake.asked(), 1);
}
