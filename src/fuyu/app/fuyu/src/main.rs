#![windows_subsystem = "windows"]

mod again;
mod app;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod autostart;
mod backup;
mod beside;
mod bundled;
mod card_keys;
mod chime;
mod crash;
mod dialog;
mod disk;
mod dress;
mod engine;
mod goodbye;
mod greeting;
mod handed;
mod helper;
mod journal;
mod lost;
mod market;
#[cfg(target_os = "macos")]
#[path = "menu/mac/mod.rs"]
mod menu;
mod moving;
mod offer;
mod old;
mod old_desktop;
mod parting;
mod permissions;
mod phones;
mod pick;
mod pins;
mod places;
mod plugins;
mod proxy;
#[cfg(windows)]
mod register;
mod revival;
mod ring;
mod settings;
mod single;
mod start;
mod tastes;
mod toasts;
mod tray;
mod update;
mod waiting;
mod words;

use std::{
    path::Path,
    process::ExitCode,
    sync::{Arc, mpsc as knocks},
    time::{Duration, Instant},
};

use app_sandbox::{Options, Reopen, Sandbox};
use app_shell_settings::{Level, Safe};
use futures::channel::mpsc;

use crate::{
    app::{Boot, Event},
    lost::Lost,
    places::{Missing, Places},
    revival::{Mood, Next},
    single::{Old, Turn},
    start::{Asks, PLUGINS, REVIVED, Start, Why},
    waiting::Waiting,
    words::{Lang, Word},
};

const PATIENCE: Duration = Duration::from_secs(5);
const DISKS_COME_UP: Duration = Duration::from_secs(20);

fn main() -> ExitCode {
    let begun = Instant::now();
    let words = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned());
    match start::read(words, &std::env::current_dir().unwrap_or_default()) {
        Start::Plugins => app_sandbox::serve().map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS),
        Start::Ocr => if app_system_all::run_ocr() { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        Start::Uninstall { delete_data } => parting::run(begun, delete_data),
        Start::FinishUpdate { plan } => if update::watch(&plan) { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        Start::Main { why, safe, asks, watched } => {
            let code = open(begun, why, safe, asks, watched);
            if code == ExitCode::SUCCESS {
                update::closes_by_itself();
            }
            code
        }
    }
}

fn sandbox(mood: Mood, revives: bool) -> std::io::Result<Arc<Sandbox>> {
    let program = std::env::current_exe()?;
    let mut args = vec![REVIVED.to_owned()];
    args.extend(mood.level().map(|level| start::safely(level).to_owned()));
    let reopen = Reopen { program: program.to_string_lossy().into_owned(), args };
    let note = Arc::new(|line: String| log::info!("plugins: {line}"));
    let reopen = revives.then_some(reopen);
    Ok(Arc::new(Sandbox::new(Options { program, args: vec![PLUGINS.into()], reopen, note })))
}

fn open(begun: Instant, why: Why, safe: Option<Level>, asks: Asks, watched: bool) -> ExitCode {
    let lang = Lang::of_this_computer();
    let program = std::env::current_exe().ok();
    let look = || Places::locate(|name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    let patience = if why == Why::Autostart { DISKS_COME_UP } else { Duration::ZERO };
    let ask_again = |lost: &Lost| {
        let (word, at) = match lost {
            Lost::Folder(at) => (Word::FolderIsGone, at),
            Lost::Note(at) => (Word::NoteIsBroken, at),
        };
        dialog::retry(Word::Name.text(lang), &format!("{}\n\n{}", word.text(lang), at.display()), lang)
    };
    let places = match lost::find(look, patience, ask_again) {
        Ok(Some(places)) => places,
        Ok(None) => return ExitCode::SUCCESS,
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
    update::note_a_trial(&places.data, watched);
    let held = why == Why::Asked && app_shell_native::shift_down();
    let safe = safe.max(held.then_some(Level::Official));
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
    log::info!("starting, {why:?}, safe {safe:?}");
    let mut mood = safe.map_or(Mood::Usual, |level| Mood::Safe(Safe { level, crashed: false }));
    let mut wait = Duration::ZERO;
    if why == Why::Revived {
        let verdict = revival::count(&places.crashes(), app_system_base::clock::wall_ms());
        mood = verdict.mood(safe);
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
            waiting::run(Waiting { name, places, lang, asks, safe: mood.level() }, turn)
        }
        Some((Old::Gone(kept), _)) => kept,
        None => None,
    };
    if autostart::is_looked_after(why, places::BESIDE_THE_INSTALLED) {
        autostart::mend_later();
    }
    #[cfg(windows)]
    if !places::BESIDE_THE_INSTALLED {
        register::offer_later();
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
    if !update::resume(&places.data) {
        log::logger().flush();
        return ExitCode::SUCCESS;
    }
    let on_trial = update::waits_to_be_confirmed(&places.data.join("update"));
    let mut backed_up = match backup::while_busy(Word::BackingUp.text(lang), || backup::before_opening(&places)) {
        Ok(said) => said,
        Err(stuck) => {
            log::error!("a restore stopped halfway and Fuyu stays closed: {}", stuck.0);
            log::logger().flush();
            dialog::tell(Word::Name.text(lang), Word::HalfRestored.text(lang), lang);
            return ExitCode::FAILURE;
        }
    };
    let lang = Lang::chosen(tastes::language_in(&places.settings()));
    if on_trial && let update::Untouched::Close { unsaid } = update::keep_data_safe(&places.data) {
        if let Some(short) = unsaid {
            let why = if short == 0 { Word::NotOpenedNoBackup } else { Word::NotOpenedNoRoom };
            dialog::tell(Word::Name.text(lang), &why.text(lang).replacen("{}", &short.to_string(), 1), lang);
        }
        log::logger().flush();
        return ExitCode::FAILURE;
    }
    goodbye::hold(turn);
    if mood == Mood::Usual && backed_up.is_empty() && !on_trial {
        match moving::before_opening(&places, program.as_deref().and_then(Path::parent)) {
            moving::Opening::Here(said) => backed_up.extend(said),
            moving::Opening::Again => {
                if let Some(shut) = &shut {
                    shut();
                }
                if !again::once_more() {
                    dialog::tell(Word::Name.text(lang), Word::OpenByHand.text(lang), lang);
                }
                goodbye::end()
            }
        }
    }
    match sandbox(mood, !on_trial) {
        Ok(sandbox) => app::run(Boot { begun, mood, backed_up, lang, asks, places, shut, sandbox, events, inbox }),
        Err(error) => log::error!("Fuyu does not know where it is: {error}"),
    }
    goodbye::end()
}
