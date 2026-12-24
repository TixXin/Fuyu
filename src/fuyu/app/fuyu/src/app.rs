use std::{
    cell::Cell,
    fs::File,
    process::{Command, Stdio},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use app_sandbox::Sandbox;
use app_shell_native::{Moment, Signals, Tray, TrayTold};
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender},
};
use gpui::{App, AppContext, AsyncApp, QuitMode, WindowHandle};

use crate::{
    island::{self, Island, Mood},
    start::{Asks, RESTARTED},
    tray::{self, Pick},
    words::Lang,
};

const LOOK_AT_THE_TOP: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub enum Event {
    Moment(Moment),
    Tray(TrayTold),
    Handed(Asks),
}

pub struct Boot {
    pub begun: Instant,
    pub mood: Mood,
    pub lang: Lang,
    pub asks: Asks,
    pub turn: File,
    pub sandbox: Rc<Sandbox>,
    pub events: UnboundedSender<Event>,
    pub inbox: UnboundedReceiver<Event>,
}

struct Desk {
    island: WindowHandle<Island>,
    sandbox: Rc<Sandbox>,
    restart: Rc<Cell<bool>>,
    _tray: Option<Tray>,
}

fn guard(sandbox: &Sandbox) {
    if let Err(error) = sandbox.stand_guard() {
        log::error!("nobody will reopen Fuyu after a crash: {error}");
    }
}

fn open_again() {
    let opened = std::env::current_exe()
        .and_then(|program| Command::new(program).arg(RESTARTED).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
    if let Err(error) = opened {
        log::error!("Fuyu could not start again: {error}");
    }
}

fn wanted(asks: &Asks) {
    if !asks.links.is_empty() || !asks.files.is_empty() {
        log::info!("asked for {} links and {} files, nobody takes them yet", asks.links.len(), asks.files.len());
    }
}

impl Desk {
    fn unfold(&self, cx: &mut AsyncApp) {
        drop(self.island.update(cx, |island, window, cx| island.unfold(true, window, cx)));
    }

    fn hear(&self, event: Event, cx: &mut AsyncApp) {
        match event {
            Event::Moment(moment) => self.moment(moment, cx),
            Event::Tray(TrayTold::Clicked(_)) => {}
            Event::Tray(TrayTold::Picked(id)) => match Pick::read(&id) {
                Some(Pick::Show) => self.unfold(cx),
                Some(Pick::Restart) => {
                    self.restart.set(true);
                    cx.update(|cx| cx.quit());
                }
                Some(Pick::Quit) => cx.update(|cx| cx.quit()),
                None => log::warn!("the tray has no row called {id}"),
            },
            Event::Handed(asks) => {
                wanted(&asks);
                self.unfold(cx);
            }
        }
    }

    fn moment(&self, moment: Moment, cx: &mut AsyncApp) {
        match moment {
            Moment::Rescaled(_) | Moment::ScreensChanged | Moment::Resumed => drop(self.island.update(cx, |island, _, _| island.sit())),
            Moment::Pressed(at) => drop(self.island.update(cx, |island, window, cx| island.pressed(at, window, cx))),
            Moment::SessionEnding => self.sandbox.close(),
            Moment::SessionStays => guard(&self.sandbox),
            Moment::AskedToClose => cx.update(|cx| cx.quit()),
            Moment::Activated | Moment::Deactivated | Moment::SpaceChanged => {}
        }
    }
}

fn say_goodbye(cx: &App, sandbox: &Rc<Sandbox>, restart: &Rc<Cell<bool>>) {
    let (sandbox, restart) = (Rc::clone(sandbox), Rc::clone(restart));
    cx.on_app_quit(move |_| {
        sandbox.close();
        if restart.get() {
            open_again();
        }
        log::info!("closed");
        log::logger().flush();
        std::future::ready(())
    })
    .detach();
}

async fn run_desk(boot: Boot, restart: Rc<Cell<bool>>, cx: &mut AsyncApp) -> Result<(), String> {
    let Boot { begun, mood, lang, asks, turn, sandbox, events, mut inbox } = boot;
    let _turn = turn;
    let moments = events.clone();
    let told = Rc::new(move |moment| drop(moments.unbounded_send(Event::Moment(moment))));
    let signals = Signals::listen(told.clone()).map_err(|error| format!("system messages: {error}"))?;
    let island = cx
        .open_window(island::options(), move |window, cx| cx.new(|cx| Island::new(signals, told, mood, lang, window, cx)))
        .await
        .map_err(|error| format!("the island window: {error:#}"))?;
    let picks = events.clone();
    let tray = cx.update(|_| tray::show(lang, Arc::new(move |told| drop(picks.unbounded_send(Event::Tray(told))))));
    let tray = tray.inspect_err(|error| log::error!("there is no tray icon: {error}")).ok();
    log::info!("the island is up after {} ms", begun.elapsed().as_millis());
    wanted(&asks);
    let desk = Desk { island, sandbox, restart, _tray: tray };
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK_AT_THE_TOP).await;
            if island.update(cx, |island, _, _| island.hold_top(begun.elapsed())).is_err() {
                return;
            }
        }
    })
    .detach();
    while let Some(event) = inbox.next().await {
        desk.hear(event, cx);
    }
    Ok(())
}

pub fn run(boot: Boot) {
    gpui_platform::application().with_quit_mode(QuitMode::Explicit).run(move |cx: &mut App| {
        island::install(cx);
        let sandbox = Rc::clone(&boot.sandbox);
        guard(&sandbox);
        let restart = Rc::new(Cell::new(false));
        say_goodbye(cx, &sandbox, &restart);
        cx.spawn(async move |cx| {
            if let Err(error) = run_desk(boot, restart, cx).await {
                panic!("Fuyu cannot start without {error}");
            }
        })
        .detach();
    });
}
