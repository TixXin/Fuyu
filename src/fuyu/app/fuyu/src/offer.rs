use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use app_kernel::{Package, Source};
use app_market::{Refused, Vouched, is_older, market::{Key, Stuck}};
use app_shell_core::arbiter::{
    attention::Cause,
    banner::{Banner, Button},
    lane::Lane,
};
use app_shell_ui::Notice;
use futures::channel::mpsc::UnboundedSender;
use tempfile::TempDir;

use crate::{
    app::{Event, Running},
    places,
    ring::FUYU,
    words::{Lang, Word},
};

const HEAD: &str = "install ";
const YES: &str = "yes";
const NO: &str = "no";
const ENDING: &str = "fuyu";
const AT_ONCE: usize = 5;
const UP_BY: Duration = Duration::from_secs(15);
const SAID_MS: f64 = 8_000.0;

pub struct Offer {
    pub id: Arc<str>,
    pub title: String,
    pub version: String,
    file: String,
    folder: TempDir,
    pub official: bool,
}

#[derive(Debug)]
pub struct Unfit {
    word: Word,
    pub detail: String,
}

pub enum Told {
    Read(Offer),
    Unread { file: String, why: Unfit },
    Pressed { key: String, action: String },
    Installed { title: String, well: bool },
}

#[derive(Default)]
pub struct Offers(HashMap<String, Offer>);

pub fn is_package(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

pub fn is_key(id: &str) -> bool {
    id.starts_with(HEAD)
}

fn key(id: &str) -> String {
    format!("{HEAD}{id}")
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

const fn who_vouches(market: &[Key], is_for_trying: bool) -> &[Key] {
    if is_for_trying { market } else { &[] }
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
        file,
        folder,
        official,
    })
}

fn shown(file: &Path) -> String {
    file.file_name().map_or_else(|| file.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn wait_for(engine: &Running) {
    let begun = Instant::now();
    while engine.get().is_none() && begun.elapsed() < UP_BY {
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn look(files: Vec<String>, lang: Lang, engine: Running, events: UnboundedSender<Event>) {
    let work = move || {
        wait_for(&engine);
        for file in files.iter().map(PathBuf::from).take(AT_ONCE) {
            let market = engine.get().map(|engine| engine.trusted()).unwrap_or_default();
            let market = who_vouches(market, places::BESIDE_THE_INSTALLED);
            let allowed = |offer: Offer| {
                let allowed = engine.get().map_or(Ok(()), |engine| engine.allows(&offer));
                allowed.map(|()| offer).map_err(Unfit::from)
            };
            let newer = |offer: Offer| match engine.get().and_then(|engine| engine.version_of(&offer.id)) {
                Some(now) if offer.official && is_older(&offer.version, &now) => Err(Unfit { word: Word::Older, detail: format!("{} is older than {now}", offer.version) }),
                _ => Ok(offer),
            };
            let told = match read(&file, market, lang).and_then(newer).and_then(allowed) {
                Ok(offer) => Told::Read(offer),
                Err(why) => Told::Unread { file: shown(&file), why },
            };
            drop(events.unbounded_send(Event::Offer(told)));
        }
    };
    if let Err(error) = std::thread::Builder::new().name("offers".into()).spawn(work) {
        log::error!("the packages were not read: {error}");
    }
}

fn say(id: String, title: String, body: String) -> Notice {
    let cause = Cause::UserEvent { at: app_system_base::clock::wall_ms() as f64 };
    let banner = Banner { plugin: FUYU.to_owned(), id, cause, title, body, lasts_ms: Some(SAID_MS), ..Banner::default() };
    Notice { banner, ..Notice::default() }
}

pub fn unread(file: &str, why: &Unfit, lang: Lang) -> Notice {
    say(format!("unread {file}"), Word::NotAPlugin.text(lang).to_owned(), format!("{file} · {}", why.word.text(lang)))
}

pub fn installed(title: &str, well: bool, lang: Lang) -> Notice {
    let (word, body) = if well { (Word::Installed, "") } else { (Word::NotInstalled, Word::SeeLog.text(lang)) };
    say(format!("installed {title}"), word.text(lang).replace("{}", title), body.to_owned())
}

impl Offers {
    pub fn ask(&mut self, offer: Offer, now: Option<&str>, lang: Lang) -> Notice {
        let key = key(&offer.id);
        let title = match now {
            Some(_) => Word::Replace,
            None => Word::Install,
        };
        let versions = match now {
            Some(now) if now != offer.version => format!("{now} → {}", offer.version),
            _ => offer.version.clone(),
        };
        let button = |action: &str, word: Word| Button { action: action.to_owned(), label: word.text(lang).to_owned(), ..Button::default() };
        let checked = if offer.official { Word::Checked } else { Word::Unchecked };
        let banner = Banner {
            plugin: FUYU.to_owned(),
            id: key.clone(),
            lane: Lane::NeedsYou,
            cause: Cause::NeedsAnswer,
            title: title.text(lang).replace("{}", &offer.title),
            body: format!("{} {versions} · {}", offer.id, checked.text(lang).replace("{}", &offer.file)),
            buttons: vec![button(YES, Word::InstallIt), button(NO, Word::NotNow)],
            ..Banner::default()
        };
        self.0.insert(key, offer);
        Notice { banner, ..Notice::default() }
    }

    pub fn answered(&mut self, key: &str, action: &str) -> Option<Offer> {
        self.0.remove(key).filter(|_| action == YES)
    }
}

impl Offer {
    pub fn folder(&self) -> PathBuf {
        self.folder.path().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(version: &str) -> Offer {
        Offer { id: "@a/b".into(), title: "Tea".into(), version: version.into(), file: "tea.fuyu".into(), folder: tempfile::tempdir().unwrap(), official: false }
    }

    #[test]
    fn it_says_what_it_is_and_waits_for_a_yes() {
        let mut offers = Offers::default();
        let shown = offers.ask(offer("1.2.0"), Some("1.0.0"), Lang::En).banner;
        assert_eq!((shown.lane, shown.cause.clone()), (Lane::NeedsYou, Cause::NeedsAnswer));
        assert!(shown.title.contains("Tea") && shown.body.contains("@a/b 1.0.0 → 1.2.0") && shown.body.contains("tea.fuyu"), "{shown:?}");
        assert!(is_key(&shown.id));
        let place = offers.0[&shown.id].folder();
        assert!(offers.answered(&shown.id, NO).is_none());
        assert!(!place.exists(), "what was not wanted is thrown away");
        assert!(offers.answered(&shown.id, YES).is_none(), "an answer counts once");
        offers.ask(offer("1.2.0"), None, Lang::En);
        assert_eq!(offers.answered(&shown.id, YES).unwrap().version, "1.2.0");
    }

    #[test]
    fn a_newer_file_of_the_same_plugin_takes_the_place_of_the_older() {
        let mut offers = Offers::default();
        let first = offers.ask(offer("1.0.0"), None, Lang::Zh).banner.id;
        assert_eq!(offers.ask(offer("2.0.0"), None, Lang::Zh).banner.id, first);
        assert_eq!(offers.answered(&first, YES).unwrap().version, "2.0.0");
    }

    #[test]
    fn only_a_fuyu_file_is_a_package_and_a_broken_one_says_so() {
        assert!(is_package("C:/a/Tea.FUYU") && !is_package("C:/a/tea.zip") && !is_package("fuyu"));
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("tea.fuyu");
        std::fs::write(&file, "not a package").unwrap();
        assert_eq!(read(&file, &[], Lang::En).err().unwrap().word, Word::Damaged);
        assert_eq!(read(&folder.path().join("gone.fuyu"), &[], Lang::En).err().unwrap().word, Word::Unreadable);
    }

    #[test]
    fn a_released_fuyu_takes_no_official_plugin_from_a_file() {
        let key = [Key { key_id: "one".into(), public_key: String::new() }];
        assert!(who_vouches(&key, false).is_empty());
    }

    #[test]
    fn a_fuyu_for_trying_takes_an_official_plugin_the_market_signed_from_a_file() {
        let key = [Key { key_id: "one".into(), public_key: String::new() }];
        assert_eq!(who_vouches(&key, true), key);
    }

    #[test]
    fn it_tells_withdrawn_from_not_looked_up() {
        assert_eq!(Unfit::from(Stuck::Withdrawn("bad".into())).word, Word::TakenBack);
        assert_eq!(Unfit::from(Stuck::Expired).word, Word::NotLookedUp);
    }

    #[test]
    fn a_file_with_an_official_name_is_not_even_offered() {
        let named = |id: &str, vouched: Option<(&str, &str)>| {
            let folder = tempfile::tempdir().unwrap();
            let manifest = format!(
                "id = \"{id}\"\nversion = \"9.9.9\"\nlicense = \"MIT\"\nicon = \"i.svg\"\n[title]\nzh = \"甲\"\nen = \"A\"\n[summary]\nzh = \"甲\"\nen = \"A\"\n"
            );
            std::fs::write(folder.path().join(app_kernel::MANIFEST), manifest).unwrap();
            std::fs::write(folder.path().join(app_kernel::CODE), "").unwrap();
            let vouched = vouched.map(|(id, version)| Vouched { id: id.into(), version: version.into() });
            unpacked(folder, vouched.as_ref(), "asks.fuyu".into(), Lang::En)
        };
        assert_eq!(&*named("@a/asks", None).unwrap().id, "@a/asks");
        assert!(!named("@a/asks", Some(("@a/asks", "9.9.9"))).unwrap().official);
        for vouched in [None, Some(("@fuyu/other", "9.9.9")), Some(("@fuyu/asks", "9.9.8"))] {
            assert_eq!(named("@fuyu/asks", vouched).err().unwrap().word, Word::OfficialName);
        }
        assert!(named("@fuyu/asks", Some(("@fuyu/asks", "9.9.9"))).unwrap().official);
    }
}
