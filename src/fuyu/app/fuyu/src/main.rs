#![windows_subsystem = "windows"]

mod app;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod autostart;
mod bundled;
mod card_keys;
mod chime;
mod crash;
mod dialog;
mod dress;
mod engine;
mod goodbye;
mod handed;
mod journal;
#[cfg(target_os = "macos")]
#[path = "menu/mac/mod.rs"]
mod menu;
mod offer;
mod old;
mod parting;
mod permissions;
mod pick;
mod pins;
mod places;
mod plugins;
mod proxy;
mod revival;
mod ring;
mod settings;
mod single;
mod start;
mod tastes;
mod toasts;
mod tray;
mod waiting;
mod words;

use std::{
    path::Path,
    process::ExitCode,
    sync::{Arc, mpsc as knocks},
    time::{Duration, Instant},
};

use app_sandbox::{Options, Reopen, Sandbox};
use futures::channel::mpsc;

use crate::{
    app::{Boot, Event},
    places::{Missing, Places},
    revival::{Mood, Next, Verdict},
    single::{Old, Turn},
    start::{Asks, PLUGINS, REVIVED, SAFE, Start, Why},
    waiting::Waiting,
    words::{Lang, Word},
};

const PATIENCE: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let begun = Instant::now();
    let words = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned());
    match start::read(words, &std::env::current_dir().unwrap_or_default()) {
        Start::Plugins => app_sandbox::serve().map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS),
        Start::Uninstall { delete_data } => parting::run(begun, delete_data),
        Start::Main { why, safe, asks } => open(begun, why, safe, asks),
    }
}

fn mood(verdict: &Verdict, safe: bool) -> Mood {
    match verdict.next {
        Next::Open if !safe => Mood::Reopened,
        _ => Mood::Safe,
    }
}

fn sandbox(mood: Mood) -> std::io::Result<Arc<Sandbox>> {
    let program = std::env::current_exe()?;
    let mut args = vec![REVIVED.to_owned()];
    if mood == Mood::Safe {
        args.push(SAFE.to_owned());
    }
    let reopen = Reopen { program: program.to_string_lossy().into_owned(), args };
    let note = Arc::new(|line: String| log::info!("plugins: {line}"));
    Ok(Arc::new(Sandbox::new(Options { program, args: vec![PLUGINS.into()], reopen: Some(reopen), note })))
}

fn open(begun: Instant, why: Why, safe: bool, asks: Asks) -> ExitCode {
    let lang = Lang::of_this_computer();
    let program = std::env::current_exe().ok();
    let places = match Places::find(|name| std::env::var_os(name), program.as_deref().and_then(Path::parent)) {
        Ok(places) => places,
        Err(missing) => {
            let mut said = Word::NoFolder.text(lang).to_owned();
            if let Missing::Blocked(folder) = missing {
                said = format!("{said}\n\n{}", folder.display());
            }
            dialog::tell(Word::Name.text(lang), &said, lang);
            return ExitCode::FAILURE;
        }
    };
    let lang = Lang::chosen(tastes::language_in(&places.settings()));
    crash::arm(places.log());
    let safe = safe || (why == Why::Asked && app_shell_native::shift_down());
    let tells = matches!(why, Why::Asked | Why::Autostart);
    let mut turn = match single::take_turn(&places, tells.then_some(&asks), PATIENCE) {
        Ok(Turn::Mine(turn)) => turn,
        Ok(Turn::Handed) => return ExitCode::SUCCESS,
        Ok(Turn::Taken) if !tells => return ExitCode::SUCCESS,
        Ok(Turn::Taken) => {
            dialog::tell(Word::Name.text(lang), Word::Stuck.text(lang), lang);
            return ExitCode::FAILURE;
        }
        Err(error) => {
            dialog::tell(Word::Name.text(lang), &format!("{}\n\n{error}", Word::NoFolder.text(lang)), lang);
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = journal::start(&places.log()) {
        journal::last_words(&places.log(), &format!("no journal: {error}"));
    }
    log::info!("starting, {why:?}, safe {safe}");
    let mut mood = if safe { Mood::Safe } else { Mood::Usual };
    let mut wait = Duration::ZERO;
    if why == Why::Revived {
        let verdict = revival::count(&places.crashes(), app_system_base::clock::wall_ms());
        mood = self::mood(&verdict, safe);
        if verdict.next == Next::Ask {
            let ask = || dialog::ask(Word::Name.text(lang), Word::KeepsCrashing.text(lang), lang);
            let Some(again) = revival::ask_first(&places, turn, PATIENCE, ask) else {
                log::logger().flush();
                return ExitCode::SUCCESS;
            };
            turn = again;
        } else {
            wait = verdict.wait;
        }
    }
    let kept_from_the_old = match single::old_name(places::NAME).map(|name| (single::wait_out_the_old(&name, PATIENCE), name)) {
        Some((Old::StillOpen, name)) => {
            log::warn!("the old version is still open");
            if why == Why::Asked {
                let ask = || dialog::ask(Word::Name.text(lang), Word::OldStillOpen.text(lang), lang);
                let Some(again) = revival::ask_first(&places, turn, PATIENCE, ask) else {
                    log::logger().flush();
                    return ExitCode::SUCCESS;
                };
                turn = again;
            }
            waiting::run(Waiting { name, places, lang, asks, safe: mood == Mood::Safe }, turn)
        }
        Some((Old::Gone(kept), _)) => kept,
        None => None,
    };
    if autostart::is_looked_after(why, places::BESIDE_THE_INSTALLED) {
        autostart::mend_later();
    }
    let (events, inbox) = mpsc::unbounded();
    let (handed, (knock, knocked)) = (events.clone(), knocks::channel());
    let heard: single::Handed = Arc::new(move |asks| {
        drop(handed.unbounded_send(Event::Handed(asks)));
        let _ = knock.send(());
    });
    let door = single::answer_the_door(&places, heard);
    let called = events.clone();
    let called: single::Handed = Arc::new(move |asks| drop(called.unbounded_send(Event::OldCalled(asks))));
    if let Some(kept) = kept_from_the_old
        && let Err(error) = single::hear_the_old(kept, called)
    {
        log::error!("an old version started later will not be answered: {error}");
    }
    let shut = door.inspect_err(|error| log::error!("a second start will not be heard: {error}")).ok();
    if !wait.is_zero() {
        log::info!("waiting {wait:?} before it opens again");
        let _ = knocked.recv_timeout(wait);
    }
    log::info!("opening as {mood:?}");
    goodbye::hold(turn);
    match sandbox(mood) {
        Ok(sandbox) => app::run(Boot { begun, mood, lang, asks, places, shut, sandbox, events, inbox }),
        Err(error) => log::error!("Fuyu does not know where it is: {error}"),
    }
    goodbye::end()
}
