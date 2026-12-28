use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use super::{
    json_offer, ledger,
    plan::{self, SyncRequest, MENU_KEY, PROG_ID, PROG_ID_KEY},
    registry::{self, Registry},
    shell_open,
};

#[derive(Default)]
struct Fake {
    values: BTreeMap<(String, String), String>,
    extension_classes: Vec<String>,
    refuse_deletes: bool,
    deleted_trees: Vec<String>,
}

impl Registry for Fake {
    fn read_string(&mut self, key: &str, name: &str) -> Option<String> {
        self.values.get(&(key.to_string(), name.to_string())).cloned()
    }

    fn set_string(&mut self, key: &str, name: &str, data: &str) -> Result<(), String> {
        self.values.insert((key.to_string(), name.to_string()), data.to_string());
        Ok(())
    }

    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        if self.refuse_deletes {
            return Err("busy".to_string());
        }
        self.values.remove(&(key.to_string(), name.to_string()));
        Ok(())
    }

    fn delete_tree(&mut self, key: &str) -> Result<(), String> {
        if self.refuse_deletes {
            return Err("busy".to_string());
        }
        self.deleted_trees.push(key.to_string());
        let prefix = format!(r"{key}\");
        self.values.retain(|(path, _), _| path != key && !path.starts_with(&prefix));
        Ok(())
    }

    fn extension_keys(&mut self) -> Vec<String> {
        self.extension_classes.clone()
    }

    fn class_default(&mut self, class: &str) -> Option<String> {
        self.read_string(&format!(r"Software\Classes\{class}"), "")
    }

    fn class_values(&mut self, class: &str) -> Vec<String> {
        let key = format!(r"Software\Classes\{class}");
        self.values.keys().filter(|(path, name)| *path == key && !name.is_empty()).map(|(_, name)| name.clone()).collect()
    }

    fn class_subkeys(&mut self, class: &str) -> Vec<String> {
        let prefix = format!(r"Software\Classes\{class}\");
        let names: BTreeSet<&str> = self.values.keys().filter_map(|(path, _)| path.strip_prefix(&prefix)?.split('\\').next()).collect();
        names.into_iter().map(ToString::to_string).collect()
    }
}

impl Fake {
    fn install(&mut self, prog_id: &str) {
        self.set_string(&format!(r"Software\Classes\{prog_id}\shell\open\command"), "", r#""C:\other.exe" "%1""#).unwrap();
    }

    fn offer(&mut self, extension: &str, prog_id: &str) {
        self.set_string(&open_with_key(extension), prog_id, "").unwrap();
    }

    fn choose(&mut self, extension: &str, prog_id: &str) {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{extension}\UserChoice");
        self.set_string(&key, "ProgId", prog_id).unwrap();
    }

    fn offers_fuyu(&self, extension: &str) -> bool {
        self.values.contains_key(&(open_with_key(extension), PROG_ID.to_string()))
    }
}

fn open_with_key(extension: &str) -> String {
    format!(r"Software\Classes\.{extension}\OpenWithProgids")
}

fn opened_by_two_programs(extensions: &[&str]) -> Fake {
    let mut fake = Fake::default();
    for prog_id in ["Other.Program", "Another.Program"] {
        fake.install(prog_id);
        for extension in extensions {
            fake.offer(extension, prog_id);
        }
    }
    fake
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-shell-integration-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn request(enabled: bool, extensions: &[&str]) -> SyncRequest {
    SyncRequest { enabled, extensions: extensions.iter().map(ToString::to_string).collect(), menu_label: "用浮屿处理…".to_string() }
}

const EXE: &str = r"C:\Program Files\Fuyu\fuyu.exe";

#[test]
fn extensions_are_lowercased_deduplicated_and_never_programs() {
    let raw: Vec<String> = ["PNG", ".jpg", "png", "exe", ".BAT", "ps1", "", "a b", "tar.gz", "x".repeat(17).as_str(), "7z"].iter().map(ToString::to_string).collect();
    assert_eq!(plan::normalize_extensions(&raw), vec!["7z", "jpg", "png"]);
    let many: Vec<String> = (0..300).map(|at| format!("e{at}")).collect();
    assert_eq!(plan::normalize_extensions(&many).len(), plan::MAX_EXTENSIONS);
}

#[test]
fn turned_off_or_without_extensions_wants_nothing() {
    assert_eq!(plan::desired(EXE, &request(false, &["png"]), &mut |_| true).unwrap(), plan::Desired::default());
    assert_eq!(plan::desired(EXE, &request(true, &["exe"]), &mut |_| true).unwrap(), plan::Desired::default());
    assert!(plan::desired("", &request(true, &["png"]), &mut |_| true).is_err());
    assert!(plan::desired(r#"C:\a"b\fuyu.exe"#, &request(true, &["png"]), &mut |_| true).is_err());
}

#[test]
fn turned_on_registers_one_open_with_entry_and_one_fixed_menu_entry_under_hkcu() {
    let wanted = plan::desired(EXE, &request(true, &["png", "jpg"]), &mut |_| true).unwrap();
    assert_eq!(wanted.trees, vec![PROG_ID_KEY.to_string(), MENU_KEY.to_string()]);
    assert_eq!(wanted.extensions, vec!["jpg", "png"]);
    assert!(wanted.writes.iter().all(|item| item.key.starts_with(r"Software\Classes\")));
    let value = |key: &str, name: &str| wanted.writes.iter().find(|item| item.key == key && item.name == name).map(|item| item.data.clone());
    assert_eq!(value(&format!(r"{PROG_ID_KEY}\shell\open\command"), "").unwrap(), format!(r#""{EXE}" --shell-open "%1""#));
    assert_eq!(value(&format!(r"{MENU_KEY}\command"), "").unwrap(), format!(r#""{EXE}" --shell-open --context-menu "%1""#));
    assert_eq!(value(MENU_KEY, "").unwrap(), "用浮屿处理…");
    assert_eq!(value(MENU_KEY, "MultiSelectModel").unwrap(), "Player");
    assert_eq!(value(MENU_KEY, "AppliesTo").unwrap(), r#"System.FileExtension:=".jpg" OR System.FileExtension:=".png""#);
    assert_eq!(value(r"Software\Classes\.png\OpenWithProgids", PROG_ID).unwrap(), "");
    assert_eq!(wanted.values.len(), 2);
}

#[test]
fn menu_labels_are_cleaned_and_fall_back_to_english() {
    assert_eq!(plan::menu_label("  Use &Fuyu\u{0}  "), "Use Fuyu");
    assert_eq!(plan::menu_label("   "), "Handle with Fuyu…");
    assert_eq!(plan::menu_label(&"长".repeat(200)).chars().count(), 64);
}

#[test]
fn syncing_writes_then_a_shorter_list_removes_what_is_no_longer_wanted() {
    let dir = temp_dir("sync");
    let path = dir.join(ledger::FILE_NAME);
    let mut fake = opened_by_two_programs(&["png", "jpg"]);

    let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["png", "jpg"])).unwrap();
    assert_eq!(report.extensions, vec!["jpg", "png"]);
    assert!(fake.values.contains_key(&(r"Software\Classes\.jpg\OpenWithProgids".to_string(), PROG_ID.to_string())));
    assert_eq!(ledger::load(&path).values.len(), 2);
    assert_eq!(ledger::load(&path).extensions, vec!["jpg", "png"]);

    registry::reconcile(&mut fake, &path, EXE, &request(true, &["png"])).unwrap();
    assert_eq!(ledger::load(&path).extensions, vec!["png"]);
    assert!(!fake.values.contains_key(&(r"Software\Classes\.jpg\OpenWithProgids".to_string(), PROG_ID.to_string())));
    assert!(fake.values.contains_key(&(r"Software\Classes\.png\OpenWithProgids".to_string(), PROG_ID.to_string())));
    assert_eq!(
        fake.values[&(MENU_KEY.to_string(), "AppliesTo".to_string())],
        r#"System.FileExtension:=".png""#
    );

    registry::reconcile(&mut fake, &path, EXE, &request(false, &["png"])).unwrap();
    assert!(!fake.values.keys().any(|(key, _)| key.contains("Fuyu") || key.starts_with(PROG_ID_KEY)));
    assert!(fake.values.contains_key(&(r"Software\Classes\.png\OpenWithProgids".to_string(), "Other.Program".to_string())));
    assert!(!path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn what_cannot_be_deleted_stays_in_the_ledger_for_the_next_try() {
    let dir = temp_dir("retry");
    let path = dir.join(ledger::FILE_NAME);
    let mut fake = opened_by_two_programs(&["png", "jpg"]);
    registry::reconcile(&mut fake, &path, EXE, &request(true, &["png", "jpg"])).unwrap();
    fake.refuse_deletes = true;
    let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["png"])).unwrap();
    assert_eq!((report.leftovers, report.withdrawn), (1, false));
    assert_eq!(ledger::load(&path).values.len(), 2);
    fake.refuse_deletes = false;
    let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["png"])).unwrap();
    assert_eq!((report.leftovers, report.withdrawn), (0, true));
    assert_eq!(ledger::load(&path).values.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fuyu_joins_open_with_only_where_windows_keeps_opening_the_file_the_same_way() {
    type Setup = fn(&mut Fake);
    let dir = temp_dir("join");
    let cases: [(&str, bool, Setup); 12] = [
        ("nothing else opens it", false, |_| {}),
        ("one program is offered", false, |fake| fake.offer("md", "Editor")),
        ("one program is the default", false, |fake| fake.set_string(r"Software\Classes\.md", "", "Editor").unwrap()),
        ("the default is offered too", false, |fake| {
            fake.set_string(r"Software\Classes\.md", "", "Editor").unwrap();
            fake.offer("md", "editor");
        }),
        ("two programs are offered", true, |fake| {
            fake.offer("md", "Editor");
            fake.offer("md", "Viewer");
        }),
        ("a default and another program", true, |fake| {
            fake.set_string(r"Software\Classes\.md", "", "Editor").unwrap();
            fake.offer("md", "Viewer");
        }),
        ("the second program is gone", false, |fake| {
            fake.offer("md", "Editor");
            fake.offer("md", "Uninstalled");
        }),
        ("the second program never becomes the default", false, |fake| {
            fake.set_string(r"Software\Classes\Viewer", "AllowSilentDefaultTakeOver", "").unwrap();
            fake.offer("md", "Editor");
            fake.offer("md", "Viewer");
        }),
        ("the second program is an old Fuyu entry", false, |fake| {
            fake.install(json_offer::PROG_ID);
            fake.offer("md", "Editor");
            fake.offer("md", json_offer::PROG_ID);
        }),
        ("the user chose a program", true, |fake| fake.choose("md", "Editor")),
        ("the chosen program is gone", false, |fake| {
            fake.choose("md", "Uninstalled");
            fake.offer("md", "Editor");
        }),
        ("the user chose Fuyu", true, |fake| fake.choose("md", PROG_ID)),
    ];
    for (at, (name, joins, setup)) in cases.into_iter().enumerate() {
        let mut fake = Fake::default();
        fake.install("Editor");
        fake.install("Viewer");
        setup(&mut fake);
        let before = fake.values.clone();
        let path = dir.join(format!("{at}.json"));
        for _ in 0..2 {
            let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["md"])).unwrap();
            assert_eq!((fake.offers_fuyu("md"), report.withdrawn), (joins, false), "{name}");
        }
        assert_eq!(fake.values[&(MENU_KEY.to_string(), "AppliesTo".to_string())], r#"System.FileExtension:=".md""#, "{name}");
        assert!(before.iter().all(|(value, data)| fake.values.get(value) == Some(data)), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_earlier_entry_is_withdrawn_when_too_few_programs_are_left() {
    let dir = temp_dir("withdraw");
    let path = dir.join(ledger::FILE_NAME);
    let mut fake = opened_by_two_programs(&["md", "png"]);
    registry::reconcile(&mut fake, &path, EXE, &request(true, &["md", "png"])).unwrap();
    assert!(fake.offers_fuyu("md") && fake.offers_fuyu("png"));

    fake.delete_value(&open_with_key("md"), "Another.Program").unwrap();
    let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["md", "png"])).unwrap();
    assert!(report.withdrawn);
    assert_eq!(report.extensions, vec!["md", "png"]);
    assert!(!fake.offers_fuyu("md") && fake.offers_fuyu("png"));
    assert!(fake.values.contains_key(&(open_with_key("md"), "Other.Program".to_string())));
    assert_eq!(
        fake.values[&(MENU_KEY.to_string(), "AppliesTo".to_string())],
        r#"System.FileExtension:=".md" OR System.FileExtension:=".png""#
    );
    assert_eq!(ledger::load(&path).values.len(), 1);

    let report = registry::reconcile(&mut fake, &path, EXE, &request(true, &["md", "png"])).unwrap();
    assert!(!report.withdrawn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn uninstalling_removes_the_fixed_keys_and_sweeps_every_extension_even_without_a_ledger() {
    let dir = temp_dir("uninstall");
    let path = dir.join(ledger::FILE_NAME);
    let mut fake = Fake::default();
    fake.choose("png", PROG_ID);
    registry::reconcile(&mut fake, &path, EXE, &request(true, &["png"])).unwrap();
    assert!(fake.offers_fuyu("png"));
    fs::remove_file(&path).unwrap();
    fake.extension_classes = vec![r"Software\Classes\.png".to_string(), r"Software\Classes\.txt".to_string()];
    fake.values.insert((r"Software\Classes\.txt\OpenWithProgids".to_string(), PROG_ID.to_string()), String::new());
    fake.values.insert((r"Software\Classes\.txt\OpenWithProgids".to_string(), "Keep.Me".to_string()), String::new());

    assert_eq!(registry::remove_all(&mut fake, &path), 0);
    assert!(fake.deleted_trees.contains(&PROG_ID_KEY.to_string()) && fake.deleted_trees.contains(&MENU_KEY.to_string()));
    let classes: Vec<_> = fake.values.keys().filter(|(key, _)| key.starts_with(r"Software\Classes\")).cloned().collect();
    assert_eq!(classes, vec![(open_with_key("txt"), "Keep.Me".to_string())]);
    assert!(!path.exists());
    let _ = fs::remove_dir_all(&dir);
}

fn with_the_old_json_offer(others: &[(&str, &str, &str)]) -> Fake {
    let mut fake = Fake::default();
    let command = format!(r"{}\shell\open\command", json_offer::PROG_ID_KEY);
    let ours = [(json_offer::OFFER_KEY, json_offer::PROG_ID, ""), (json_offer::PROG_ID_KEY, "", "Fuyu Action"), (command.as_str(), "", EXE)];
    for (key, name, data) in ours.iter().chain(others) {
        fake.set_string(key, name, data).unwrap();
    }
    fake
}

#[test]
fn starting_takes_fuyu_off_json_files_and_leaves_every_other_program_there() {
    let others = [
        (r"Software\Classes\.fuyuaction", "", "Fuyu Action"),
        (r"Software\Classes\.json", "", "VSCode.json"),
        (json_offer::OFFER_KEY, "VSCode.json", ""),
        (r"Software\Classes\Fuyu Action\shell\open\command", "", EXE),
        (json_offer::CHOICE_KEYS[0], "ProgId", "VSCode.json"),
    ];
    let mut fake = with_the_old_json_offer(&others);
    assert_eq!(json_offer::withdraw(&mut fake), Ok(true));
    let mut kept = Fake::default();
    for (key, name, data) in others {
        kept.set_string(key, name, data).unwrap();
    }
    assert_eq!(fake.values, kept.values);
    assert_eq!(json_offer::withdraw(&mut fake), Ok(false));
    assert_eq!(fake.values, kept.values);
}

#[test]
fn someone_who_chose_fuyu_for_json_files_keeps_that_until_fuyu_is_uninstalled() {
    for choice in json_offer::CHOICE_KEYS {
        let mut fake = with_the_old_json_offer(&[(choice, "ProgId", json_offer::PROG_ID)]);
        assert_eq!(json_offer::withdraw(&mut fake), Ok(true));
        assert_eq!(fake.read_string(json_offer::OFFER_KEY, json_offer::PROG_ID), None);
        assert_eq!(fake.read_string(json_offer::PROG_ID_KEY, "").as_deref(), Some("Fuyu Action"));
        assert_eq!(json_offer::withdraw(&mut fake), Ok(false));

        assert_eq!(json_offer::remove(&mut fake), Ok(()));
        assert_eq!(fake.values.keys().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), [choice]);
    }
}

#[test]
fn a_damaged_ledger_reads_as_empty() {
    let dir = temp_dir("damaged");
    let path = dir.join(ledger::FILE_NAME);
    fs::write(&path, "{ not json").unwrap();
    assert!(ledger::load(&path).is_empty());
    assert!(ledger::load(&dir.join("missing.json")).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

fn files(dir: &Path, names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|name| {
            let path = dir.join(name);
            fs::write(&path, "x").unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect()
}

#[test]
fn the_shell_open_flag_collects_files_and_folders_while_blocking_dangerous_ones() {
    let dir = temp_dir("args");
    let made = files(&dir, &["a.png", "b.jpg", "c.exe"]);
    let folder = dir.join("folder");
    let bundle = dir.join("evil.app");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&bundle).unwrap();
    let folder_str = folder.to_string_lossy().into_owned();
    let bundle_str = bundle.to_string_lossy().into_owned();
    let args = [
        "fuyu.exe".to_string(),
        "--shell-open".to_string(),
        "--context-menu".to_string(),
        made[0].clone(),
        made[1].clone(),
        made[2].clone(),
        folder_str.clone(),
        bundle_str,
        made[0].clone(),
    ];
    let batch = shell_open::parse(args.iter(), None).unwrap();
    assert_eq!(batch.source, "context-menu");
    assert_eq!(batch.files, vec![made[0].clone(), made[1].clone(), folder_str.clone()]);
    assert_eq!(batch.directories, vec![folder_str]);
    assert_eq!(batch.rejected, 2);

    let plain = shell_open::parse(["--shell-open".to_string(), made[0].clone()].iter(), None).unwrap();
    assert_eq!(plain.source, "open-with");
    assert!(plain.directories.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn without_the_flag_nothing_is_taken_and_a_bad_argument_still_reports() {
    let dir = temp_dir("noflag");
    let made = files(&dir, &["a.png"]);
    assert!(shell_open::parse([made[0].clone()].iter(), None).is_none());
    let batch = shell_open::parse(["--shell-open".to_string(), "nope.png".to_string(), r"..\x.png".to_string()].iter(), Some(&dir)).unwrap();
    assert!(batch.files.is_empty());
    assert_eq!(batch.rejected, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn quoted_names_glued_into_one_argument_are_split_and_the_list_is_capped() {
    let dir = temp_dir("glued");
    let made = files(&dir, &["a b.png", "c.png"]);
    let glued = format!("\"{}\" \"{}\"", made[0], made[1]);
    let batch = shell_open::parse(["--shell-open".to_string(), glued].iter(), None).unwrap();
    assert_eq!(batch.files, made);

    let many: Vec<String> = (0..shell_open::MAX_FILES + 5).map(|at| format!("f{at}.txt")).collect();
    let paths = files(&dir, &many.iter().map(String::as_str).collect::<Vec<_>>());
    let mut args = vec!["--shell-open".to_string()];
    args.extend(paths);
    let batch = shell_open::parse(args.iter(), None).unwrap();
    assert_eq!(batch.files.len(), shell_open::MAX_FILES);
    assert_eq!(batch.rejected, 5);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn files_opened_by_the_finder_become_one_batch_and_other_links_pass_through() {
    let dir = temp_dir("opened");
    let made = files(&dir, &["a.png", "run.exe"]);
    let urls = vec![
        url::Url::from_file_path(&made[0]).unwrap(),
        url::Url::from_file_path(&made[1]).unwrap(),
        url::Url::parse("fuyu://market/install/a/b").unwrap(),
    ];
    let (batch, rest) = shell_open::split_opened_urls(&urls);
    let batch = batch.unwrap();
    assert_eq!(batch.files, vec![made[0].clone()]);
    assert_eq!(batch.rejected, 1);
    assert_eq!(rest.len(), 1);
    assert!(shell_open::split_opened_urls(&rest).0.is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn files_the_system_hands_over_one_process_at_a_time_come_out_as_one_batch_per_source() {
    let batch = |files: &[&str], directories: &[&str], source: &'static str, rejected: usize| shell_open::ShellOpenBatch {
        files: files.iter().map(|name| (*name).to_string()).collect(),
        directories: directories.iter().map(|name| (*name).to_string()).collect(),
        source,
        rejected,
    };
    let merged = shell_open::merge(vec![
        batch(&["a.png", "docs"], &["docs"], "context-menu", 0),
        batch(&["b.png"], &[], "context-menu", 0),
        batch(&["a.png", "c.png"], &[], "context-menu", 1),
        batch(&["d.png"], &[], "open-with", 0),
    ]);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].source, "context-menu");
    assert_eq!(merged[0].files, vec!["a.png", "docs", "b.png", "c.png"]);
    assert_eq!(merged[0].directories, vec!["docs"]);
    assert_eq!(merged[0].rejected, 1);
    assert_eq!(merged[1].files, vec!["d.png"]);

    let many: Vec<String> = (0..shell_open::MAX_FILES + 3).map(|at| format!("f{at}.png")).collect();
    let capped = shell_open::merge(many.iter().map(|name| batch(&[name], &[], "context-menu", 0)).collect());
    assert_eq!(capped.len(), 1);
    assert_eq!(capped[0].files.len(), shell_open::MAX_FILES);
    assert_eq!(capped[0].rejected, 3);
}

#[test]
fn classify_dropped_separates_folders_blocks_dangerous_extensions_and_enforces_cap() {
    let dir = temp_dir("classify");
    let made = files(&dir, &["photo.png", "script.ps1", "bad.exe"]);
    let folder = dir.join("project-dir");
    let bundle = dir.join("launcher.app");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&bundle).unwrap();
    let folder_str = folder.to_string_lossy().into_owned();
    let bundle_str = bundle.to_string_lossy().into_owned();
    let parent_traversal = format!("{}/../escape.png", dir.to_string_lossy());

    let result = shell_open::classify_dropped(&[
        made[0].clone(),
        folder_str.clone(),
        made[1].clone(),
        made[2].clone(),
        bundle_str,
        parent_traversal,
        folder_str.clone(),
    ]);
    assert_eq!(result.files, vec![made[0].clone(), folder_str.clone()]);
    assert_eq!(result.directories, vec![folder_str]);
    assert_eq!(result.rejected, 4);

    let many_names: Vec<String> = (0..shell_open::MAX_FILES + 4).map(|at| format!("d{at}.txt")).collect();
    let many_paths = files(&dir, &many_names.iter().map(String::as_str).collect::<Vec<_>>());
    let capped = shell_open::classify_dropped(&many_paths);
    assert_eq!(capped.files.len(), shell_open::MAX_FILES);
    assert_eq!(capped.rejected, 4);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn opened_finder_urls_preserve_directories_and_reject_app_bundles() {
    let dir = temp_dir("opened-dir");
    let folder = dir.join("workspace");
    let bundle = dir.join("tool.app");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&bundle).unwrap();
    let urls = vec![
        url::Url::from_file_path(&folder).unwrap(),
        url::Url::from_file_path(&bundle).unwrap(),
    ];
    let (batch, rest) = shell_open::split_opened_urls(&urls);
    let batch = batch.unwrap();
    let folder_str = folder.to_string_lossy().into_owned();
    assert_eq!(batch.files, vec![folder_str.clone()]);
    assert_eq!(batch.directories, vec![folder_str]);
    assert_eq!(batch.rejected, 1);
    assert!(rest.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parses_shell_integration_toggle_and_localized_menu_label() {
    assert!(!super::parse_enabled(None));
    assert!(!super::parse_enabled(Some("{}")));
    assert!(!super::parse_enabled(Some(r#"{"enabled":false}"#)));
    assert!(super::parse_enabled(Some(r#"{"enabled":true}"#)));
    assert_eq!(super::menu_label_for(crate::locale::Locale::Chinese), "用浮屿处理…");
    assert_eq!(super::menu_label_for(crate::locale::Locale::English), "Handle with Fuyu…");
}
