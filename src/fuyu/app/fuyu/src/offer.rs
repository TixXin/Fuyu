mod cleanup;
mod preview;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use app_kernel::{Kernel, Package, Patience, Source, Status};
use app_market::{Refused, Vouched, is_older, market::{Key, Stuck}};
use app_shell_core::arbiter::{
    attention::Cause,
    banner::{Banner, Button},
    desk::Reply,
    lane::Lane,
};
use app_shell_ui::{Island, Notice};
use fuyu_api::{PluginRuntime, Words};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AsyncApp, WindowHandle};
use tempfile::TempDir;

use crate::{
    app::{Event, Running},
    ring::FUYU,
    words::{Lang, Word},
};

const HEAD: &str = "install ";
const YES: &str = "yes";
const NO: &str = "no";
const ENDING: &str = "fuyu";
const UP_BY: Duration = Duration::from_secs(15);
const SAID_MS: f64 = 8_000.0;

pub struct Offer {
    pub id: Arc<str>,
    pub title: String,
    pub version: String,
    runtime: PluginRuntime,
    preview: preview::Preview,
    file: String,
    folder: cleanup::Folder,
    pub official: bool,
}

#[derive(Debug)]
pub struct Unfit {
    word: Word,
    pub detail: String,
}

pub enum Told {
    Files { files: Vec<String>, lang: Lang, engine: Running },
    Read(Offer),
    Unread { file: String, why: Unfit },
    Pressed { key: String, action: String },
    Installed { title: String, well: bool, off: bool },
    NotDeveloping,
    Clashes { title: Words },
}

struct Pending {
    request: String,
    offer: Offer,
}

#[derive(Default)]
pub struct Offers {
    pending: HashMap<String, Pending>,
    next: u64,
    folders: Weak<cleanup::Folders>,
}

pub fn is_package(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

pub fn is_key(id: &str) -> bool {
    id.starts_with(HEAD)
}

fn key(id: &str) -> String {
    format!("{HEAD}{id}")
}

pub fn dismiss_action(banner: &Banner) -> Option<String> {
    if banner.plugin != FUYU || !is_key(&banner.id) || banner.id == HEAD
        || banner.lane != Lane::NeedsYou || banner.cause != Cause::NeedsAnswer || banner.is_request()
        || banner.buttons.len() != 2
    {
        return None;
    }
    let action = |choice: &str| {
        banner.buttons.iter().find_map(|button| {
            let (name, request) = button.action.split_once(':')?;
            (name == choice).then_some((&button.action, request))
        })
    };
    let (cancel, request) = action(NO)?;
    let (_, confirm) = action(YES)?;
    let (stamp, number) = request.split_once('-')?;
    (request == confirm && !stamp.is_empty() && stamp.bytes().all(|b| b.is_ascii_hexdigit())
        && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .then(|| cancel.clone())
}

impl From<Refused> for Unfit {
    fn from(refused: Refused) -> Self {
        let word = match refused {
            Refused::TooLarge(_) => Word::TooLarge,
            Refused::Program(_) => Word::HasProgram,
            Refused::Disk(_) => Word::Unreadable,
            Refused::Damaged(_) | Refused::Unsupported(_) | Refused::Name { .. } => Word::Damaged,
        };
        Self { word, detail: refused.to_string() }
    }
}

impl From<Stuck> for Unfit {
    fn from(stuck: Stuck) -> Self {
        let word = if matches!(stuck, Stuck::Withdrawn(_)) { Word::TakenBack } else { Word::NotLookedUp };
        Self { word, detail: stuck.to_string() }
    }
}

fn read(file: &Path, market: &[Key], lang: Lang) -> Result<Offer, Unfit> {
    let folder = tempfile::tempdir().map_err(Refused::from)?;
    let vouched = app_market::unpack_for(file, folder.path(), market)?;
    unpacked(folder, vouched.as_ref(), shown(file), lang)
}

fn unpacked(folder: TempDir, vouched: Option<&Vouched>, file: String, lang: Lang) -> Result<Offer, Unfit> {
    let package = Package::read(folder.path()).map_err(|detail| Unfit { word: Word::Damaged, detail })?;
    let is_named = vouched.is_some_and(|vouched| *vouched.id == *package.id && vouched.version == package.manifest.version);
    let ordinary = Source::File.may_bring(&package.id);
    let official = is_named && ordinary.is_err();
    if !official {
        ordinary.map_err(|detail| Unfit { word: Word::OfficialName, detail })?;
    }
    Ok(Offer {
        id: package.id,
        title: package.manifest.title.get(lang.locale()).to_owned(),
        version: package.manifest.version.clone(),
        runtime: package.manifest.runtime,
        preview: preview::Preview::default(),
        file,
        folder: cleanup::Folder::new(folder),
        official,
    })
}

fn shown(file: &Path) -> String {
    file.file_name().map_or_else(|| file.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn wait_for(engine: &Running, stopped: impl Fn() -> bool) {
    let begun = Instant::now();
    while engine.get().is_none() && begun.elapsed() < UP_BY && !stopped() {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn inspect(files: impl IntoIterator<Item = String>, lang: Lang, engine: &Running, mut tell: impl FnMut(Told)) {
    for file in files.into_iter().map(PathBuf::from) {
        match preview::inspect(&file, lang, engine.get()) {
            Ok(offer) => tell(Told::Read(offer)),
            Err(why) => tell(Told::Unread { file: shown(&file), why }),
        }
    }
}

impl Told {
    fn post(mut self, folders: &Arc<cleanup::Folders>, events: &UnboundedSender<Event>) {
        if let Self::Read(offer) = &mut self && !offer.folder.hold(folders) {
            return;
        }
        drop(events.unbounded_send(Event::Offer(self)));
    }
}

pub fn look(files: Vec<String>, lang: Lang, engine: Running, events: UnboundedSender<Event>) {
    drop(events.unbounded_send(Event::Offer(Told::Files { files, lang, engine })));
}

pub fn notify(island: WindowHandle<Island>, notice: Notice, cx: &mut AsyncApp) -> Option<Reply> {
    let result = island.update(cx, |island, window, cx| island.notify_user(notice, window, cx));
    log::info!("asked about a package: {result:?}");
    result.ok()
}

fn say(id: String, title: String, body: String) -> Notice {
    let cause = Cause::UserEvent { at: app_system_base::clock::wall_ms() as f64 };
    let banner = Banner { plugin: FUYU.to_owned(), id, cause, title, body, lasts_ms: Some(SAID_MS), ..Banner::default() };
    Notice { banner, ..Notice::default() }
}

pub fn unread(file: &str, why: &Unfit, lang: Lang) -> Notice {
    say(format!("unread {file}"), Word::NotAPlugin.text(lang).to_owned(), format!("{} · {file}", why.word.text(lang)))
}

pub fn installed(title: &str, well: bool, off: bool, lang: Lang) -> Notice {
    let (word, body) = match (well, off) {
        (false, _) => (Word::NotInstalled, Word::SeeLog.text(lang)),
        (true, true) => (Word::Installed, Word::InstalledOff.text(lang)),
        (true, false) => (Word::Installed, ""),
    };
    say(format!("installed {title}"), word.text(lang).replace("{}", title), body.to_owned())
}

pub fn not_developing(lang: Lang) -> Notice {
    say("developer mode".into(), Word::DeveloperOff.text(lang).to_owned(), Word::DeveloperOffHelp.text(lang).to_owned())
}

pub fn clashes(title: &Words, lang: Lang) -> Notice {
    let title = title.get(lang.locale());
    say(format!("clash {title}"), Word::DeveloperClash.text(lang).replace("{}", title), Word::DeveloperClashHelp.text(lang).to_owned())
}

impl Offers {
    pub fn read_files(&mut self, files: Vec<String>, lang: Lang, engine: Running, events: UnboundedSender<Event>, cx: &mut AsyncApp) {
        let folders = self.folders.upgrade().unwrap_or_else(|| {
            let folders = cx.update(cleanup::Folders::start);
            self.folders = Arc::downgrade(&folders);
            folders
        });
        let work = move || {
            let stopped = || events.is_closed() || folders.stopped();
            wait_for(&engine, stopped);
            let files = files.into_iter().take_while(|_| !stopped());
            inspect(files, lang, &engine, |told| told.post(&folders, &events));
        };
        if let Err(error) = std::thread::Builder::new().name("offers".into()).spawn(work) {
            log::error!("the packages were not read: {error}");
        }
    }

    pub fn present(&mut self, offer: Offer, now: Option<&str>, lang: Lang, show: impl FnOnce(Notice) -> Option<Reply>) {
        let key = key(&offer.id);
        self.next += 1;
        let request = format!("{:x}-{}", app_system_base::clock::wall_ms(), self.next);
        let button = |choice: &str, word: Word| Button {
            action: format!("{choice}:{request}"),
            label: word.text(lang).to_owned(),
            ..Button::default()
        };
        let (title, body) = offer.question(now, lang);
        let banner = Banner {
            plugin: FUYU.to_owned(),
            id: key.clone(),
            lane: Lane::NeedsYou,
            cause: Cause::NeedsAnswer,
            title,
            body,
            buttons: vec![button(YES, Word::InstallIt), button(NO, Word::NotNow)],
            ..Banner::default()
        };
        let reply = show(Notice { banner, ..Notice::default() });
        if matches!(reply, Some(Reply::Shown | Reply::Queued { .. })) {
            self.pending.insert(key, Pending { request, offer });
        }
    }

    pub fn answered(&mut self, key: &str, action: &str) -> Option<Offer> {
        let (choice, request) = action.split_once(':')?;
        if !matches!(choice, YES | NO) || self.pending.get(key)?.request != request {
            return None;
        }
        let mut offer = self.pending.remove(key)?.offer;
        (choice == YES && offer.folder.claim()).then_some(offer)
    }

    pub fn refresh_notices(&mut self, island: &mut Island, refresh: impl FnOnce(&mut Island)) {
        let before: Vec<_> = self.pending.keys().filter_map(|key| {
            let banner = island.desk().banners().banner(FUYU, key)?;
            Some((key.clone(), dismiss_action(banner)?))
        }).collect();
        refresh(island);
        for (key, cancel) in before {
            if island.desk().banners().position(FUYU, &key).is_none() {
                drop(self.answered(&key, &cancel));
            }
        }
    }

    pub fn lost(&mut self, relay: WindowHandle<Island>, cx: &mut AsyncApp) {
        if self.pending.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending);
        drop(relay.update(cx, |island, window, cx| {
            for (key, preview) in &pending {
                let banner = island.desk().banners().banner(FUYU, key);
                if banner.and_then(dismiss_action).is_some_and(|action| action == format!("{NO}:{}", preview.request)) {
                    island.withdraw(FUYU, key, window, cx);
                }
            }
        }));
    }

    pub fn stop(&mut self) {
        if let Some(folders) = self.folders.upgrade() {
            folders.stop();
        }
        self.pending.clear();
    }
}

impl Offer {
    pub async fn install(&self, kernel: &Kernel, safe: bool) -> Result<bool, String> {
        let source = if self.official { Source::Official } else { Source::File };
        let id = kernel.install_local(self.folder(), source, Patience::User, safe).await?;
        Ok(safe && matches!(kernel.status(&id), Some(Status::Off { .. })))
    }

    pub fn folder(&self) -> PathBuf {
        self.folder.path.clone()
    }

    pub fn fits(&self, now: Option<&str>, allowed: impl FnOnce() -> Result<(), Stuck>) -> Result<(), Unfit> {
        if !self.official {
            return Ok(());
        }
        if let Some(now) = now.filter(|now| is_older(&self.version, now)) {
            return Err(Unfit { word: Word::Older, detail: format!("{} is older than {now}", self.version) });
        }
        allowed().map_err(Unfit::from)
    }

    pub fn refused(&self, why: Unfit) -> Told {
        Told::Unread { file: self.file.clone(), why }
    }
}

#[test]
fn all_six_files_reach_confirmation_or_report_their_own_error() {
    let folder = tempfile::tempdir().unwrap();
    let files = (1..=6).map(|i| folder.path().join(format!("{i}.fuyu")).display().to_string());
    let mut failed = Vec::new();
    inspect(files, Lang::En, &Running::default(), |told| match told {
        Told::Unread { file, .. } => failed.push(file),
        _ => panic!("no file exists"),
    });
    assert_eq!(failed, ["1.fuyu", "2.fuyu", "3.fuyu", "4.fuyu", "5.fuyu", "6.fuyu"]);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "../../kernel/tests/fake/mod.rs"]
pub(crate) mod fake;

#[cfg(test)]
#[tokio::test]
async fn phone_approvals_follow_the_verified_running_market_copy_without_a_bundle() {
    use app_system_all::{Roles, phones};
    use fuyu_api::Caller;

    let world = fake::World::new();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/offer/signed.fuyu");
    let trusted = [Key {
        key_id: "64535b77842aa11f".into(),
        public_key: "G4QP2PoICD8sAXWrOA+7QO6pMqNvc3fQsibH/Z6YPrc=".into(),
    }];
    let offer = read(&file, &trusted, Lang::En).unwrap();
    let id = &offer.id;
    let script = std::fs::read_to_string(offer.folder().join(app_kernel::CODE)).unwrap();
    world.fakes.script(&script, fake::quiet);
    world.kernel.verify_market_packages(move |package| Vouched::installed_digest(package, &trusted));
    let roles = Roles { phone: id.to_string(), list: id.to_string() };
    let phones = phones(&world.kernel, None, roles, None);
    let mut caller = Caller::of(id);
    caller.path.push(Arc::clone(id));

    offer.install(&world.kernel, false).await.unwrap();
    world.up(id).await;
    assert!(!phones.is_phone(&caller));
    world.kernel.install_checked(offer.folder(), Source::Official, Patience::User, None).await.unwrap();
    world.up(id).await;
    assert!(phones.is_phone(&caller));
    let local = world.kernel.snapshots(id).remove(0).name;
    offer.install(&world.kernel, false).await.unwrap();
    assert!(!phones.is_phone(&caller));
    let market = world.kernel.snapshots(id).into_iter().find(|copy| copy.name != local).unwrap();
    world.kernel.go_back_to(id, &market.name).await.unwrap();
    assert!(phones.is_phone(&caller));
    let installed = world.kernel.plugins().remove(0).folder;
    let code = installed.join(app_kernel::CODE);
    std::fs::write(&code, "changed").unwrap();
    assert!(!phones.is_phone(&caller));
    std::fs::write(&code, script).unwrap();
    std::fs::remove_file(installed.join("fuyu-signature.json")).unwrap();
    assert!(!phones.is_phone(&caller));
    world.kernel.close().await;
}
