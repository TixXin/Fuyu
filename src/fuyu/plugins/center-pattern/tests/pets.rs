use std::collections::BTreeSet;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use center_pattern::pets::{PetSource, scan_all};
use center_pattern::sheet::MAX_SHEET_BYTES;
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_base::timer::FakeTimer;
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, Kind, KnownDirs, Listing, Put, Read, Remove, Rename, Stat,
    State, Status,
};

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fake services answer immediately"),
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn webp_vp8l(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x00\x00WEBPVP8L\x00\x00\x00\x00\x2f".to_vec();
    bytes.extend(((width - 1) | ((height - 1) << 14) | (1 << 28)).to_le_bytes());
    bytes.extend([0; 5]);
    bytes
}

fn sheet_webp() -> Vec<u8> {
    webp_vp8l(1536, 1872)
}

fn write_pet(fs: &FakeFs, root: &str, id: &str, manifest: &str, sheet: &str, bytes: &[u8]) {
    fs.put(&format!("{root}/{id}/pet.json"), manifest.as_bytes());
    fs.put(&format!("{root}/{id}/{sheet}"), bytes);
}

struct LinkFs {
    inner: Arc<FakeFs>,
    links: BTreeSet<String>,
    fail_list: Mutex<Option<String>>,
}

impl Fs for LinkFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        let forced = self.fail_list.lock().unwrap().clone();
        if let Some(msg) = forced {
            return Box::pin(async move { Err(Failure::new("io", msg)) });
        }
        let path = request.path.clone();
        let links = self.links.clone();
        Box::pin(async move {
            let mut listing = self.inner.list(caller, request).await?;
            for entry in &mut listing.entries {
                let full = format!("{}/{}", path.trim_end_matches('/'), entry.name);
                if links.contains(&full) {
                    entry.kind = Kind::Link;
                }
            }
            Ok(listing)
        })
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        let paths = request.paths.clone();
        let links = self.links.clone();
        Box::pin(async move {
            let mut statuses = self.inner.stat(caller, request).await?;
            for (path, status) in paths.iter().zip(statuses.iter_mut()) {
                if links.contains(path) && status.state == State::Present {
                    status.link = true;
                }
            }
            Ok(statuses)
        })
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, request)
    }
}

#[test]
fn lists_valid_pets_skips_broken_and_handles_bom_and_fallback() {
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    let app = "/home/.fuyu/pets";
    let codex = "/home/.codex/pets";
    let sheet = sheet_webp();

    write_pet(&fs, app, "Dimo", "\u{feff}{\"displayName\":\"Mine\"}", "spritesheet.webp", &sheet);
    write_pet(&fs, codex, "dimo", r#"{"displayName":"Codex"}"#, "spritesheet.webp", &sheet);
    write_pet(&fs, codex, "chispa", r#"{"displayName":"Chispa"}"#, "spritesheet.webp", &sheet);
    write_pet(&fs, codex, "pixel", "{}", "spritesheet.png", &png(768, 936));
    write_pet(&fs, codex, "mislabeled", "{}", "spritesheet.webp", &png(1536, 1872));
    write_pet(&fs, codex, "named", r#"{"spritesheetPath":"sheet.png"}"#, "sheet.png", &png(1536, 2288));
    write_pet(&fs, codex, "fallback", r#"{"spritesheetPath":"../x.webp"}"#, "spritesheet.png", &png(1536, 1872));
    write_pet(&fs, codex, "fake", "{}", "spritesheet.webp", b"<svg onload=alert(1)>");
    write_pet(&fs, codex, "bad-json", "{nope", "spritesheet.webp", &sheet);
    write_pet(&fs, codex, "square", "{}", "spritesheet.png", &png(1536, 1536));
    write_pet(&fs, codex, "huge", "{}", "spritesheet.png", &png(6144, 7488));

    let mut oversized = sheet.clone();
    oversized.resize(MAX_SHEET_BYTES as usize + 1, 0);
    write_pet(&fs, codex, "big", "{}", "spritesheet.webp", &oversized);

    let result = now(scan_all(
        fs,
        timer,
        vec![
            (PetSource::App, app.to_owned()),
            (PetSource::Codex, codex.to_owned()),
        ],
        None,
        "zh-CN".to_owned(),
    ));
    assert!(result.error.is_none());

    let ids: Vec<&str> = result.pets.iter().map(|pet| pet.id.as_str()).collect();
    assert_eq!(ids, ["Dimo", "chispa", "fallback", "mislabeled", "named", "pixel"]);
    assert_eq!(result.pets[0].display_name, "Mine");
    assert_eq!(result.pets[0].source, PetSource::App);
    assert_eq!(result.pets[4].rows, 11);
    assert_eq!(result.pets[5].display_name, "pixel");
}

#[test]
fn scans_plugin_mascots_with_bom_cap_and_disabled_filter() {
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    let plugins = "/home/.fuyu/plugins-v3";
    let pkg = format!("{plugins}/packages/@acme/pets");

    fs.put(&format!("{pkg}/mascots/neko/pet.json"), "\u{feff}{\"displayName\":\"Neko\"}");
    fs.put(&format!("{pkg}/mascots/neko/sheet.webp"), sheet_webp());
    fs.put(
        &format!("{pkg}/package.json"),
        "\u{feff}{\"name\":\"@acme/pets\",\"fuyu\":{\"mascots\":[\
         {\"id\":\"neko\",\"name\":{\"zh-CN\":\"像素小猫\",\"en\":\"Pixel Neko\"},\"kind\":\"pixel\",\"file\":\"mascots/neko/pet.json\",\"sheet\":\"mascots/neko/sheet.webp\"},\
         {\"id\":\"escape\",\"name\":\"Escape\",\"kind\":\"pixel\",\"file\":\"../outside/pet.json\"},\
         {\"id\":\"vector-one\",\"name\":\"Vector\",\"kind\":\"vector\",\"file\":\"mascots/neko/pet.json\"}\
         ]}}",
    );

    let enabled = now(scan_all(
        fs.clone(),
        timer.clone(),
        Vec::new(),
        Some(plugins.to_owned()),
        "zh-CN".to_owned(),
    ));
    assert_eq!(enabled.pets.len(), 1);
    assert_eq!(enabled.pets[0].id, "plugin.acme.pets.neko");
    assert_eq!(enabled.pets[0].display_name, "像素小猫");
    assert_eq!(enabled.pets[0].source, PetSource::Plugin);

    fs.put(
        &format!("{plugins}/plugins.yml"),
        "- id: \"@acme/pets\"\n  enabled: false\n",
    );
    let disabled = now(scan_all(fs, timer, Vec::new(), Some(plugins.to_owned()), "zh-CN".to_owned()));
    assert!(disabled.pets.is_empty());
}

#[test]
fn refuses_symlinks_and_junctions_and_reports_io_failure() {
    let inner = Arc::new(FakeFs::default());
    let root = "/home/.codex/pets";
    write_pet(&inner, root, "inside", "{}", "spritesheet.webp", &sheet_webp());
    write_pet(&inner, root, "linked-dir", "{}", "spritesheet.webp", &sheet_webp());
    write_pet(&inner, root, "linked-sheet", "{}", "spritesheet.webp", &sheet_webp());

    let links = BTreeSet::from([
        format!("{root}/linked-dir"),
        format!("{root}/linked-sheet/spritesheet.webp"),
    ]);
    let fs = Arc::new(LinkFs {
        inner,
        links,
        fail_list: Mutex::new(None),
    });
    let timer = Arc::new(FakeTimer::default());

    let scanned = now(scan_all(
        fs.clone(),
        timer.clone(),
        vec![(PetSource::Codex, root.to_owned())],
        None,
        "en".to_owned(),
    ));
    assert_eq!(
        scanned.pets.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["inside"]
    );

    *fs.fail_list.lock().unwrap() = Some("permission denied".to_owned());
    let failed = now(scan_all(
        fs,
        timer,
        vec![(PetSource::Codex, root.to_owned())],
        None,
        "en".to_owned(),
    ));
    assert!(failed.pets.is_empty());
    assert_eq!(failed.error.as_deref(), Some("permission denied"));
}

#[test]
fn paces_large_pet_scans_across_turns() {
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    let root = "/home/.codex/pets";
    let sheet = sheet_webp();
    let long_manifest = format!("{{\"displayName\":\"{}\"}}", "a".repeat(4000));
    for idx in 0..40 {
        write_pet(&fs, root, &format!("pet-{idx:02}"), &long_manifest, "spritesheet.webp", &sheet);
    }

    let result = now(scan_all(
        fs,
        timer.clone(),
        vec![(PetSource::Codex, root.to_owned())],
        None,
        "en".to_owned(),
    ));
    assert_eq!(result.pets.len(), 40);
    assert!(!timer.waits().is_empty(), "large scans must yield via Pace");
}
