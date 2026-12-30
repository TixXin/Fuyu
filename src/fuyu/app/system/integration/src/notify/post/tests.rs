use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use app_system_base::{
    Code,
    flow::{Heard, begin},
    oneshot::wait,
    trace::silent,
};
use fuyu_system_base::Caller;
use fuyu_system_integration::notify::{Button, FakeNotify, Notify};
use serde_json::json;

use super::*;

#[derive(Default)]
struct Desk {
    shown: Mutex<Vec<String>>,
    posts: Mutex<Vec<(Post, bool)>>,
    asks: AtomicUsize,
    locked: AtomicBool,
}

#[derive(Default)]
struct Installed(Mutex<HashMap<String, u32>>);

impl Plugins for Installed {
    fn installation(&self, plugin: &str) -> Option<String> {
        self.0.lock().unwrap().get(plugin).map(u32::to_string)
    }

    fn name(&self, plugin: &str) -> Option<String> {
        Some(format!("name of {plugin}"))
    }

    fn locale(&self) -> String {
        "en-US".into()
    }
}

impl Native for Arc<Desk> {
    fn state(&self) -> Result<Quiet> {
        let access = if self.asks.load(Ordering::Relaxed) == 0 {
            Access::Undecided
        } else {
            Access::Allowed
        };
        Ok(Quiet {
            access,
            ..Quiet::default()
        })
    }

    fn authorize(&self) -> Result<bool> {
        self.asks.fetch_add(1, Ordering::Relaxed);
        Ok(true)
    }

    fn locked(&self) -> Option<bool> {
        Some(self.locked.load(Ordering::SeqCst))
    }

    fn words_when_locked(&self) -> bool {
        false
    }

    fn show(&self, tag: &str, post: &Post, passive: bool) -> Result<()> {
        self.posts.lock().unwrap().push((post.clone(), passive));
        self.shown.lock().unwrap().push(tag.to_owned());
        Ok(())
    }

    fn close(&self, tag: &str) -> Result<()> {
        self.shown.lock().unwrap().retain(|t| t != tag);
        Ok(())
    }

    fn present(&self) -> Result<HashSet<String>> {
        Ok(self.shown.lock().unwrap().iter().cloned().collect())
    }
}

fn posting(desk: &Arc<Desk>, installed: Arc<Installed>) -> Posting {
    Posting {
        routes: Arc::new(Routes::new(Box::new(desk.clone()), installed)),
    }
}

fn notice() -> Post {
    Post {
        id: "1".into(),
        title: "Title".into(),
        buttons: vec![Button {
            id: "open".into(),
            label: "Open".into(),
        }],
        ..Post::default()
    }
}

#[test]
fn only_a_user_can_prompt_and_only_the_sender_gets_the_button() {
    let desk = Arc::new(Desk::default());
    let posts = posting(&desk, Arc::default());
    let show =
        |owner: &str, update, user| posts.put(owner, notice(), update, user, &silent(), || false);
    assert_eq!(
        show("a", false, false).unwrap_err().code,
        Code::OsPermission
    );
    assert_eq!(posts.state().unwrap().access, Access::Undecided);
    assert_eq!(show("b", true, true).unwrap_err().code, Code::NotFound);
    show("a", false, true).unwrap();
    show("b", false, false).unwrap();
    show("a", true, false).unwrap();
    assert_eq!(desk.asks.load(Ordering::Relaxed), 1);
    let tags = desk.shown.lock().unwrap().clone();
    assert_eq!(tags[0], tags[2]);
    assert_ne!(tags[0], tags[1]);
    let (a, b) = (Heard::default(), Heard::default());
    let (mut watch_a, mut watch_b) = (posts.watch("a", a.out()), posts.watch("b", b.out()));
    assert!(begin(&mut watch_a).is_pending() && begin(&mut watch_b).is_pending());
    posts.routes.clicked(&tags[0], Some(3));
    posts.routes.clicked(&tags[0], Some(0));
    posts.routes.clicked(&tags[0], None);
    assert_eq!(a.take(), [json!({"id":"1","button":"open"})]);
    posts.release("b");
    posts.routes.clicked(&tags[1], None);
    assert!(b.take().is_empty());
    assert!(!desk.shown.lock().unwrap().contains(&tags[1]));
}

#[test]
fn fake_replaces_and_withdraws_only_its_own_notification() {
    let fake = FakeNotify::default();
    fake.set_quiet(Quiet {
        access: Access::Allowed,
        ..Quiet::default()
    });
    let caller = || Caller::of(&Arc::from("test"));
    wait(fake.show(caller(), notice())).unwrap();
    let edited = Post {
        title: "New".into(),
        ..notice()
    };
    wait(fake.update(caller(), edited.clone())).unwrap();
    assert_eq!(fake.posted(), [edited]);
    assert!(!wait(fake.close(Caller::default(), "1".into())).unwrap());
    assert!(wait(fake.close(caller(), "1".into())).unwrap());
    assert!(fake.posted().is_empty());
}

#[test]
fn a_late_press_reaches_only_the_installation_that_sent_it() {
    let desk = Arc::new(Desk::default());
    let installed = Arc::new(Installed::default());
    installed.0.lock().unwrap().insert("a".into(), 1);
    let posts = posting(&desk, installed.clone());
    posts.put("a", notice(), false, true, &silent(), || false).unwrap();
    let old = desk.shown.lock().unwrap()[0].clone();
    let heard = Heard::default();
    let mut watch = posts.watch("a", heard.out());
    assert!(begin(&mut watch).is_pending());
    installed.0.lock().unwrap().insert("a".into(), 2);
    posts.routes.clicked(&old, None);
    assert!(heard.take().is_empty());
    assert!(desk.shown.lock().unwrap().is_empty());
    let gone = posts.put("a", notice(), true, false, &silent(), || false);
    assert_eq!(gone.unwrap_err().code, Code::NotFound);
}

#[test]
fn a_locked_screen_takes_the_words_buttons_and_picture_until_it_opens() {
    let desk = Arc::new(Desk::default());
    desk.locked.store(true, Ordering::SeqCst);
    let posts = posting(&desk, Arc::default());
    let post = Post {
        body: "secret".into(),
        image: Some(if cfg!(windows) { "C:/a.png" } else { "/a.png" }.into()),
        ..notice()
    };
    posts.put("a", post.clone(), false, true, &silent(), || false).unwrap();
    let covered = desk.posts.lock().unwrap()[0].0.clone();
    assert_eq!(covered.title, "name of a");
    assert!(covered.buttons.is_empty() && covered.image.is_none());
    assert!(!covered.body.contains("secret"));
    let tag = desk.shown.lock().unwrap()[0].clone();
    let heard = Heard::default();
    let mut watch = posts.watch("a", heard.out());
    assert!(begin(&mut watch).is_pending());
    posts.routes.clicked(&tag, Some(0));
    assert!(heard.take().is_empty());
    desk.locked.store(false, Ordering::SeqCst);
    posts.routes.look();
    let (shown, passive) = desk.posts.lock().unwrap().last().cloned().unwrap();
    assert!(passive && shown.silent);
    assert_eq!((shown.body, shown.buttons), (post.body, post.buttons));
    posts.routes.clicked(&tag, Some(0));
    assert_eq!(heard.take(), [json!({"id":"1","button":"open"})]);
}

#[test]
fn a_full_list_makes_room_only_for_what_the_user_has_cleared_away() {
    let desk = Arc::new(Desk::default());
    let posts = posting(&desk, Arc::default());
    let show = |id: usize| {
        let post = Post {
            id: id.to_string(),
            ..notice()
        };
        posts.put("a", post, false, true, &silent(), || false)
    };
    for id in 0..64 {
        show(id).unwrap();
    }
    assert_eq!(show(64).unwrap_err().code, Code::Busy);
    let tags = desk.shown.lock().unwrap().clone();
    let cleared = [&tags[5], &tags[9]];
    desk.shown.lock().unwrap().retain(|tag| !cleared.contains(&tag));
    let heard = Heard::default();
    let mut watch = posts.watch("a", heard.out());
    assert!(begin(&mut watch).is_pending());
    show(64).unwrap();
    posts.routes.clicked(&tags[5], None);
    assert!(heard.take().is_empty());
    show(65).unwrap();
    assert_eq!(show(66).unwrap_err().code, Code::Busy);
    posts.routes.clicked(&tags[0], None);
    assert_eq!(heard.take(), [json!({"id":"0","button":null})]);
}
