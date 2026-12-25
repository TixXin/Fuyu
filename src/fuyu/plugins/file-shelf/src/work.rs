use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::api::{Caller, Out, Parts, decode};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_data::archive::{Archive, Create, MAX_NAMED, Progress};
use fuyu_system_data::fs::{At, MAX_STAT, Remove, Rename, Stat};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Output, Run, Thumbnail};
use fuyu_system_input::clipboard::{Content, Write};
use fuyu_system_integration::shell::{Open, Reveal};

use crate::Act;
use crate::item::{Item, MAX_IMAGE, Target, name, numbered, parent, stem, within};
use crate::services::{Clipboard, Fs, Image, ShellIntegration};
use crate::shelf::Found;
use crate::shots::SHOTS;

pub const THUMBS: &str = "thumbs";
pub const WORK: &str = "work";

const THUMB_SIDE: u32 = 320;
const QUALITY: u8 = 85;
const NAMES_AT_ONCE: usize = 100;
const MAX_NUMBER: usize = 10_000;
const MAX_OPENED: usize = 10;
const ARCHIVE: &str = "archive";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Missing,
    Unreachable,
    TooBig,
    Limits,
    Program,
    Stopped,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub files: Vec<Found>,
    pub left_out: Vec<String>,
    pub of_left_out: usize,
}

pub struct Seen<T> {
    pub found: Vec<Found>,
    pub done: Result<T, Trouble>,
}

fn failed(what: &str, failure: &Failure) -> Trouble {
    eprintln!("{what}: {}", failure.code);
    if failure.is(Failure::NOT_FOUND) || failure.is("gone") {
        Trouble::Missing
    } else if failure.is("unreachable") {
        Trouble::Unreachable
    } else {
        Trouble::Failed
    }
}

pub async fn look(fs: &dyn Fs, paths: Vec<String>) -> Result<Vec<Found>, Failure> {
    let mut found = Vec::with_capacity(paths.len());
    for some in paths.chunks(MAX_STAT) {
        let states = fs.stat(Caller::default(), Stat { paths: some.to_vec() }).await?;
        found.extend(some.iter().cloned().zip(&states).map(|(path, status)| Found::of(path, status)));
    }
    Ok(found)
}

async fn present(fs: &dyn Fs, items: &[Item]) -> Seen<Vec<Item>> {
    let found = match look(fs, items.iter().map(|item| item.path.clone()).collect()).await {
        Ok(found) => found,
        Err(failure) => return Seen { found: Vec::new(), done: Err(failed("the files could not be looked at", &failure)) },
    };
    let there = |item: &&Item| found.iter().any(|one| one.path == item.path && one.state == State::Present);
    let ready: Vec<Item> = items.iter().filter(there).cloned().collect();
    let silent = found.iter().any(|one| one.state == State::Unreachable);
    let done = match (ready.is_empty(), silent) {
        (false, _) => Ok(ready),
        (true, true) => Err(Trouble::Unreachable),
        (true, false) => Err(Trouble::Missing),
    };
    Seen { found, done }
}

pub async fn copy(fs: Arc<dyn Fs>, clipboard: Arc<dyn Clipboard>, items: Vec<Item>) -> Seen<()> {
    let Seen { found, done } = present(&*fs, &items).await;
    let done = match done {
        Ok(ready) => {
            let files = ready.into_iter().map(|item| item.path).collect();
            let request = Write { content: Content { files, ..Content::default() }, unrecorded: false };
            let written = clipboard.write(Caller::default(), request).await;
            written.map_err(|failure| failed("the files could not be copied", &failure))
        }
        Err(trouble) => Err(trouble),
    };
    Seen { found, done }
}

pub async fn open(fs: Arc<dyn Fs>, shell: Arc<dyn ShellIntegration>, items: Vec<Item>) -> Seen<()> {
    let Seen { found, done } = present(&*fs, &items).await;
    let ready = match done {
        Ok(ready) => ready,
        Err(trouble) => return Seen { found, done: Err(trouble) },
    };
    let mut done = Ok(());
    for item in ready.into_iter().take(MAX_OPENED) {
        if let Err(failure) = shell.open(Caller::default(), Open { target: item.path }).await {
            let program = failure.is(Failure::BAD_PARAMS) || failure.is("invalid");
            done = Err(if program { Trouble::Program } else { failed("a file could not be opened", &failure) });
        }
    }
    Seen { found, done }
}

pub async fn show_in_folder(fs: Arc<dyn Fs>, shell: Arc<dyn ShellIntegration>, items: Vec<Item>) -> Seen<()> {
    let Some(first) = items.first().map(|item| item.path.clone()) else {
        return Seen { found: Vec::new(), done: Ok(()) };
    };
    let Seen { found, done } = present(&*fs, &items).await;
    let done = match done {
        Ok(ready) => {
            let paths = in_few_folders(ready.into_iter().map(|item| item.path));
            let shown = shell.reveal(Caller::default(), Reveal { paths }).await;
            shown.map_err(|failure| failed("the files could not be shown in their folder", &failure))
        }
        Err(_) => open_folder(&*fs, &*shell, &first).await,
    };
    Seen { found, done }
}

fn in_few_folders(paths: impl Iterator<Item = String>) -> Vec<String> {
    let mut folders: Vec<String> = Vec::new();
    paths
        .filter(|path| {
            let folder = parent(path);
            let known = folders.iter().any(|one| one == folder);
            if !known && folders.len() < MAX_OPENED {
                folders.push(folder.to_owned());
                return true;
            }
            known
        })
        .collect()
}

async fn open_folder(fs: &dyn Fs, shell: &dyn ShellIntegration, path: &str) -> Result<(), Trouble> {
    let folder = parent(path).to_owned();
    match look(fs, vec![folder.clone()]).await.as_deref() {
        Ok([one]) if one.state == State::Present => {
            let opened = shell.open(Caller::default(), Open { target: folder }).await;
            opened.map_err(|failure| failed("a folder could not be opened", &failure))
        }
        Ok([one]) if one.state == State::Unreachable => Err(Trouble::Unreachable),
        Ok(_) => Err(Trouble::Missing),
        Err(failure) => Err(failed("a folder could not be looked at", failure)),
    }
}

async fn free(fs: &dyn Fs, folder: &str, stem: &str, ending: &str, from: usize) -> Result<(usize, String), Failure> {
    let mut first = from;
    while first < MAX_NUMBER {
        let names: Vec<String> = (first..first + NAMES_AT_ONCE).map(|number| within(folder, &numbered(stem, ending, number))).collect();
        let found = look(fs, names).await?;
        if let Some(at) = found.iter().position(|one| one.state == State::Missing) {
            return Ok((first + at, found[at].path.clone()));
        }
        if found.iter().any(|one| one.state == State::Unreachable) {
            return Err(Failure::new("unreachable", "the disk does not answer"));
        }
        first += NAMES_AT_ONCE;
    }
    Err(Failure::new(Failure::BAD_PARAMS, "every name is taken"))
}

async fn settle(fs: &dyn Fs, from: &str, folder: &str, stem: &str, ending: &str) -> Result<String, Failure> {
    let mut number = 0;
    loop {
        let (at, to) = free(fs, folder, stem, ending, number).await?;
        let request = Rename { from: from.to_owned(), to: to.clone(), replace: false };
        let Err(failure) = fs.rename(Caller::default(), request).await else {
            return Ok(to);
        };
        let taken = look(fs, vec![to]).await?.iter().any(|one| one.state == State::Present);
        if !taken {
            return Err(failure);
        }
        number = at + 1;
    }
}

pub async fn remove(fs: &dyn Fs, path: String) {
    let request = Remove { path, permanent: true, ..Remove::default() };
    if let Err(failure) = fs.remove(Caller::default(), request).await
        && !failure.is(Failure::NOT_FOUND)
    {
        eprintln!("a file of its own could not be removed: {}", failure.code);
    }
}

async fn turn(fs: &dyn Fs, image: &dyn Image, item: &Item, target: Target) -> Result<Found, Failure> {
    let (ending, held) = (target.extension(), format!("{WORK}/{}.{}", item.id, target.extension()));
    let request = Run {
        source: Source::Path(item.path.clone()),
        steps: Vec::new(),
        format: Some(target.format()),
        quality: (target == Target::Jpg).then_some(QUALITY),
        output: Output::File(held.clone()),
    };
    let made = image.run(Caller::default(), request).await?;
    let settled = settle(fs, &held, parent(&item.path), stem(item), ending).await;
    if settled.is_err() {
        remove(fs, held).await;
    }
    Ok(Found { path: settled?, state: State::Present, folder: false, size: made.size, remote: item.remote })
}

pub async fn convert(fs: Arc<dyn Fs>, image: Arc<dyn Image>, items: Vec<Item>, target: Target) -> Seen<Made> {
    let Seen { found, done } = present(&*fs, &items).await;
    let ready = match done {
        Ok(ready) => ready,
        Err(trouble) => return Seen { found, done: Err(trouble) },
    };
    let (mut made, mut trouble) = (Made::default(), Trouble::Failed);
    for item in ready {
        let size = found.iter().find(|one| one.path == item.path).map_or(0, |one| one.size);
        let turned = if size > MAX_IMAGE {
            Err(Trouble::TooBig)
        } else {
            turn(&*fs, &*image, &item, target).await.map_err(|failure| failed("a picture could not be converted", &failure))
        };
        match turned {
            Ok(file) => made.files.push(file),
            Err(why) => {
                trouble = why;
                made.of_left_out += 1;
                made.left_out.push(name(&item.path).to_owned());
            }
        }
    }
    made.left_out.truncate(MAX_NAMED);
    Seen { found, done: if made.files.is_empty() { Err(trouble) } else { Ok(made) } }
}

pub async fn pack(fs: Arc<dyn Fs>, archive: Arc<dyn Archive>, items: Vec<Item>, handle: Handle<Act>) -> Seen<Made> {
    let Seen { found, done } = present(&*fs, &items).await;
    let done = match done {
        Ok(ready) => zip(&*fs, &*archive, &items, &ready, handle).await,
        Err(trouble) => Err(trouble),
    };
    Seen { found, done }
}

async fn zip(fs: &dyn Fs, archive: &dyn Archive, asked: &[Item], ready: &[Item], handle: Handle<Act>) -> Result<Made, Trouble> {
    let named = match asked {
        [one] => stem(one),
        _ => ARCHIVE,
    };
    let to = free(fs, parent(&ready[0].path), named, "zip", 0).await;
    let (_, to) = to.map_err(|failure| failed("there is no place for the archive", &failure))?;
    let request = Create { paths: ready.iter().map(|item| item.path.clone()).collect(), to: to.clone() };
    let last = Arc::new(Mutex::new(Progress::default()));
    let into = Arc::clone(&last);
    let out = Out::new(Parts::new(Arc::new(move |part: Vec<u8>| {
        if let Ok(progress) = decode::<Progress>(&part) {
            handle.post(Act::Packing(progress.files, progress.of_files));
            *into.lock().unwrap_or_else(PoisonError::into_inner) = progress;
        }
    })));
    archive.create(Caller::default(), request, out).await.map_err(|failure| {
        if failure.is(Failure::BAD_PARAMS) { Trouble::Limits } else { failed("the archive could not be made", &failure) }
    })?;
    let progress = std::mem::take(&mut *last.lock().unwrap_or_else(PoisonError::into_inner));
    let gone: Vec<&Item> = asked.iter().filter(|item| !ready.contains(item)).collect();
    let mut left_out: Vec<String> = gone.iter().map(|item| name(&item.path).to_owned()).collect();
    left_out.extend(progress.left_out);
    left_out.truncate(MAX_NAMED);
    let files = look(fs, vec![to]).await.map_err(|failure| failed("the archive could not be looked at", &failure))?;
    Ok(Made { files, left_out, of_left_out: gone.len() + progress.of_left_out as usize })
}

pub async fn until_stopped<T>(stop: Arc<AtomicBool>, work: impl Future<Output = Seen<T>>) -> Seen<T> {
    let mut work = pin!(work);
    poll_fn(move |context| {
        if stop.load(Ordering::Relaxed) {
            return Poll::Ready(Seen { found: Vec::new(), done: Err(Trouble::Stopped) });
        }
        work.as_mut().poll(context)
    })
    .await
}

pub fn thumb(id: &str) -> String {
    format!("{THUMBS}/{id}.png")
}

pub async fn shrink(image: Arc<dyn Image>, id: String, path: String) -> (String, bool) {
    let request = Thumbnail { source: Source::Path(path), side: THUMB_SIDE, output: Output::File(thumb(&id)) };
    let made = image.thumbnail(Caller::default(), request).await;
    (id, made.is_ok())
}

pub async fn sweep(fs: Arc<dyn Fs>, kept_thumbs: Vec<String>, kept_shots: Vec<String>) -> Vec<String> {
    let mut made = Vec::new();
    for folder in [THUMBS, WORK, SHOTS] {
        if let Err(failure) = fs.create_dir(Caller::default(), At { path: folder.to_owned() }).await {
            eprintln!("a folder of its own could not be made: {}", failure.code);
        }
        let listed = fs.list(Caller::default(), At { path: folder.to_owned() }).await.unwrap_or_default();
        for entry in listed.entries {
            if folder == THUMBS
                && let Some(id) = entry.name.strip_suffix(".png").filter(|id| kept_thumbs.iter().any(|kept| kept == id))
            {
                made.push(id.to_owned());
                continue;
            }
            if folder == SHOTS && kept_shots.iter().any(|kept| kept.eq_ignore_ascii_case(&entry.name)) {
                continue;
            }
            remove(&*fs, within(folder, &entry.name)).await;
        }
    }
    made
}
