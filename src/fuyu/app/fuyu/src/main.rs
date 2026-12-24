#![windows_subsystem = "windows"]

mod app;
mod crash;
mod dialog;
mod engine;
mod journal;
mod places;
mod plugins;
mod revival;
mod ring;
mod single;
mod start;
mod tray;
mod words;

use std::{
    process::ExitCode,
    sync::Arc,
    time::{Duration, Instant},
};

use app_sandbox::{Options, Reopen, Sandbox};
use futures::channel::mpsc;

use crate::{
    app::{Boot, Event},
    places::Places,
    revival::{Mood, Next},
    single::Turn,
    start::{Asks, PLUGINS, REVIVED, Start, Why},
    words::{Lang, Word},
};

const PATIENCE: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let begun = Instant::now();
    let words = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned());
    match start::read(words, &std::env::current_dir().unwrap_or_default()) {
        Start::Plugins => app_sandbox::serve().map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS),
        Start::Main { why, safe, asks } => open(begun, why, safe, asks),
    }
}

fn mood(places: &Places, why: Why, safe: bool, lang: Lang) -> Option<Mood> {
    let usual = if safe { Mood::Safe } else { Mood::Usual };
    if why != Why::Revived {
        return Some(usual);
    }
    match revival::count(&places.crashes(), app_system_base::clock::wall_ms()) {
        Next::Open => Some(if safe { Mood::Safe } else { Mood::Reopened }),
        Next::Safe => Some(Mood::Safe),
        Next::Ask => dialog::ask(Word::Name.text(lang), Word::KeepsCrashing.text(lang)).then_some(Mood::Safe),
    }
}

fn sandbox() -> std::io::Result<Arc<Sandbox>> {
    let program = std::env::current_exe()?;
    let reopen = Reopen { program: program.to_string_lossy().into_owned(), args: vec![REVIVED.to_owned()] };
    let note = Arc::new(|line: String| log::info!("plugins: {line}"));
    Ok(Arc::new(Sandbox::new(Options { program, args: vec![PLUGINS.into()], reopen: Some(reopen), note })))
}

fn open(begun: Instant, why: Why, safe: bool, asks: Asks) -> ExitCode {
    let lang = Lang::of_this_computer();
    let Some(places) = Places::find(|name| std::env::var_os(name)) else {
        dialog::tell(Word::Name.text(lang), Word::NoFolder.text(lang));
        return ExitCode::FAILURE;
    };
    crash::arm(places.log());
    let safe = safe || (why == Why::Asked && app_shell_native::shift_down());
    let tells = matches!(why, Why::Asked | Why::Autostart);
    let turn = match single::take_turn(&places, tells.then_some(&asks), PATIENCE) {
        Ok(Turn::Mine(turn)) => turn,
        Ok(Turn::Handed) => return ExitCode::SUCCESS,
        Ok(Turn::Taken) if !tells => return ExitCode::SUCCESS,
        Ok(Turn::Taken) => {
            dialog::tell(Word::Name.text(lang), Word::Stuck.text(lang));
            return ExitCode::FAILURE;
        }
        Err(error) => {
            dialog::tell(Word::Name.text(lang), &format!("{}\n\n{error}", Word::NoFolder.text(lang)));
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = journal::start(&places.log()) {
        journal::last_words(&places.log(), &format!("no journal: {error}"));
    }
    log::info!("starting, {why:?}, safe {safe}");
    let (events, inbox) = mpsc::unbounded();
    let handed = events.clone();
    let door = single::answer_the_door(&places, Arc::new(move |asks| drop(handed.unbounded_send(Event::Handed(asks)))));
    if let Err(error) = door {
        log::error!("a second start will not be heard: {error}");
    }
    let Some(mood) = mood(&places, why, safe, lang) else {
        log::info!("the user left it closed");
        log::logger().flush();
        return ExitCode::SUCCESS;
    };
    log::info!("opening as {mood:?}");
    match sandbox() {
        Ok(sandbox) => app::run(Boot { begun, mood, lang, asks, places, turn, sandbox, events, inbox }),
        Err(error) => log::error!("Fuyu does not know where it is: {error}"),
    }
    log::logger().flush();
    ExitCode::SUCCESS
}
