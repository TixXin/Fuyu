use std::{
    fs::File,
    io,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::Duration,
};

use app_kit::Assets;
use app_shell_native::TrayTold;
use app_shell_settings::Level;
use futures::{StreamExt, channel::mpsc::{self, UnboundedReceiver}};
use gpui::QuitMode;
#[cfg(target_os = "macos")]
use gpui::WindowingRequest;

use crate::{
    again, dialog, goodbye,
    places::Places,
    single::{self, OldName},
    start::Asks,
    tray::{self, STOP_WAITING},
    words::{Lang, Word},
};

const LOOK_EVERY: Duration = Duration::from_secs(1);

static REMINDING: AtomicBool = AtomicBool::new(false);

pub struct Waiting {
    pub name: OldName,
    pub places: Places,
    pub lang: Lang,
    pub asks: Asks,
    pub safe: Option<Level>,
}

enum Heard {
    Free,
    Again(Asks),
    Tray(TrayTold),
}

fn watch(name: OldName, every: Duration, free: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let look = move || {
        while !single::is_free(&name) {
            std::thread::sleep(every);
        }
        free();
    };
    std::thread::Builder::new().name("old-watch".into()).spawn(look).map(drop)
}

fn remind(lang: Lang) {
    if REMINDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let tell = move || {
        dialog::tell(Word::Name.text(lang), Word::StillWaiting.text(lang), lang);
        REMINDING.store(false, Ordering::SeqCst);
    };
    if std::thread::Builder::new().name("still-waiting".into()).spawn(tell).is_err() {
        REMINDING.store(false, Ordering::SeqCst);
    }
}

async fn until_free(mut heard: UnboundedReceiver<Heard>, mut asks: Asks, again: impl Fn()) -> Option<Asks> {
    while let Some(one) = heard.next().await {
        match one {
            Heard::Free => return Some(asks),
            Heard::Again(more) => {
                asks.add(more);
                again();
            }
            Heard::Tray(TrayTold::Picked(id)) if id == STOP_WAITING => return None,
            Heard::Tray(_) => {}
        }
    }
    None
}

pub fn run(waiting: Waiting, turn: File) -> ! {
    let Waiting { name, places, lang, asks, safe } = waiting;
    log::info!("waiting for the old version to quit");
    goodbye::hold(turn);
    let (told, heard) = mpsc::unbounded();
    let free = told.clone();
    if let Err(error) = watch(name, LOOK_EVERY, move || drop(free.unbounded_send(Heard::Free))) {
        log::error!("nobody watches for the old version to quit: {error}");
        goodbye::end();
    }
    let again = told.clone();
    let door = single::answer_the_door(&places, Arc::new(move |asks| drop(again.unbounded_send(Heard::Again(asks)))));
    let application = gpui_platform::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit);
    #[cfg(target_os = "macos")]
    let application = application.with_windowing(WindowingRequest::Headless);
    #[cfg(target_os = "macos")]
    {
        let (opened, reopened) = (told.clone(), told.clone());
        application.on_open_urls(move |urls| drop(opened.unbounded_send(Heard::Again(crate::start::opened(urls)))));
        application.on_reopen(move |_| drop(reopened.unbounded_send(Heard::Again(Asks::default()))));
    }
    application.run(move |cx| {
        let picked = Arc::new(move |one| drop(told.unbounded_send(Heard::Tray(one))));
        let icon = tray::wait(lang, picked).inspect_err(|error| log::error!("no icon while waiting: {error}"));
        cx.spawn(async move |_| {
            let over = until_free(heard, asks, || remind(lang)).await;
            drop(icon);
            if let Ok(shut) = &door {
                shut();
            }
            match over {
                Some(asks) => {
                    log::info!("the old version has quit, opening");
                    again::open(safe, &asks);
                }
                None => log::info!("not waiting any longer"),
            }
            goodbye::end()
        })
        .detach();
    });
    goodbye::end()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use futures::executor::block_on;

    use super::*;

    fn asks(link: &str) -> Asks {
        Asks { links: vec![link.to_owned()], ..Asks::default() }
    }

    #[test]
    fn what_is_asked_for_while_waiting_is_kept_until_the_old_one_is_gone() {
        let (told, heard) = mpsc::unbounded();
        for one in [Heard::Again(asks("fuyu://two")), Heard::Tray(TrayTold::Picked("other".into())), Heard::Free] {
            told.unbounded_send(one).unwrap();
        }
        let reminded = Cell::new(0);
        let kept = block_on(until_free(heard, asks("fuyu://one"), || reminded.set(reminded.get() + 1)));
        assert_eq!(kept.unwrap().links, ["fuyu://one", "fuyu://two"]);
        assert_eq!(reminded.get(), 1);
    }

    #[test]
    fn the_user_can_stop_waiting() {
        let (told, heard) = mpsc::unbounded();
        told.unbounded_send(Heard::Tray(TrayTold::Picked(STOP_WAITING.into()))).unwrap();
        told.unbounded_send(Heard::Free).unwrap();
        assert!(block_on(until_free(heard, Asks::default(), || {})).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn it_notices_when_the_old_one_quits_and_not_before() {
        let folder = tempfile::tempdir().unwrap();
        let name = folder.path().join("old.sock");
        let old = std::os::unix::net::UnixListener::bind(&name).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        watch(name, Duration::from_millis(20), move || tell.send(()).unwrap()).unwrap();
        told.recv_timeout(Duration::from_millis(300)).unwrap_err();
        drop(old);
        told.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
