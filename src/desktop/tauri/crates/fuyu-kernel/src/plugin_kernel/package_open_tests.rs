use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::STANDARD, Engine};

use super::{
    encode_base64, enqueue_pending_paths, find_all_in_args, find_in_args, read_package_file,
    read_package_files, split_all_opened_urls, split_opened_urls, store_pending_path,
    take_pending_path, take_pending_path_for_window, take_pending_paths,
    take_pending_paths_for_window, validate_package_file, MAX_BATCH_PACKAGES, MAX_PACKAGE_BYTES,
};

static PENDING_QUEUE_LOCK: Mutex<()> = Mutex::new(());

struct PendingQueueGuard {
    _guard: MutexGuard<'static, ()>,
}

impl PendingQueueGuard {
    fn lock() -> Self {
        let guard = PENDING_QUEUE_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let _ = take_pending_paths();
        Self { _guard: guard }
    }
}

impl Drop for PendingQueueGuard {
    fn drop(&mut self) {
        let _ = take_pending_paths();
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("fuyu-pkg-open-{prefix}-{}-{stamp}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn finds_existing_fuyu_file_case_insensitively_and_resolves_relative_cwd() {
    let temp = TempDir::new("args");
    let lower = temp.path().join("fuyu-weather-1.0.0.fuyu");
    let upper = temp.path().join("DEMO-PLUGIN-0.2.0.FUYU");
    let mixed = temp.path().join("sample.FuYu");
    let text = temp.path().join("notes.txt");
    let folder = temp.path().join("folder.fuyu");
    fs::write(&lower, b"PK\x03\x04demo").unwrap();
    fs::write(&upper, b"PK\x03\x04upper").unwrap();
    fs::write(&mixed, b"PK\x03\x04mixed").unwrap();
    fs::write(&text, b"not a plugin").unwrap();
    fs::create_dir_all(&folder).unwrap();

    assert_eq!(
        find_in_args(["--flag", "notes.txt", "fuyu-weather-1.0.0.fuyu"], Some(temp.path())),
        Some(lower),
    );
    assert_eq!(
        find_in_args(["DEMO-PLUGIN-0.2.0.FUYU"], Some(temp.path())),
        Some(upper),
    );
    assert_eq!(
        find_in_args([mixed.as_os_str()], None),
        Some(mixed),
    );
    assert_eq!(find_in_args(["missing.fuyu"], Some(temp.path())), None);
    assert_eq!(find_in_args(["folder.fuyu"], Some(temp.path())), None);
    assert_eq!(find_in_args(["fuyu://market/install/foo"], Some(temp.path())), None);
}

#[test]
fn enforces_twenty_megabyte_package_size_limit() {
    let temp = TempDir::new("limit");
    let exact = temp.path().join("exact-limit.fuyu");
    let over = temp.path().join("over-limit.fuyu");

    let exact_file = File::create(&exact).unwrap();
    exact_file.set_len(MAX_PACKAGE_BYTES).unwrap();
    drop(exact_file);

    let over_file = File::create(&over).unwrap();
    over_file.set_len(MAX_PACKAGE_BYTES + 1).unwrap();
    drop(over_file);

    assert_eq!(validate_package_file(&exact), Some(exact.clone()));
    assert_eq!(validate_package_file(&over), None);
    assert_eq!(find_in_args(["over-limit.fuyu"], Some(temp.path())), None);

    let err = read_package_file(&over).unwrap_err();
    assert!(err.contains("20 MB"), "unexpected error: {err}");
}

#[test]
fn encodes_package_bytes_to_standard_base64_and_preserves_file_name() {
    assert_eq!(encode_base64(b""), "");
    assert_eq!(encode_base64(b"f"), "Zg==");
    assert_eq!(encode_base64(b"fo"), "Zm8=");
    assert_eq!(encode_base64(b"foo"), "Zm9v");

    let temp = TempDir::new("read");
    let pkg_path = temp.path().join("someone-clock-1.2.3.fuyu");
    let raw: Vec<u8> = (0u8..=255u8).collect();
    fs::write(&pkg_path, &raw).unwrap();

    let pkg = read_package_file(&pkg_path).unwrap();
    assert_eq!(pkg.file_name, "someone-clock-1.2.3.fuyu");
    assert_eq!(STANDARD.decode(&pkg.base64).unwrap(), raw);
}

#[test]
fn splits_opened_file_urls_from_other_urls_and_takes_pending_slot_once() {
    let temp = TempDir::new("urls");
    let pkg_path = temp.path().join("space name.fuyu");
    let other_file = temp.path().join("archive.zip");
    fs::write(&pkg_path, b"PK\x03\x04pkg").unwrap();
    fs::write(&other_file, b"PK\x03\x04zip").unwrap();

    let pkg_url = reqwest::Url::from_file_path(&pkg_path).unwrap();
    let zip_url = reqwest::Url::from_file_path(&other_file).unwrap();
    let deep_link = reqwest::Url::parse("fuyu://plugin/demo/open").unwrap();

    let (found, rest) = split_opened_urls(&[zip_url.clone(), pkg_url, deep_link.clone()]);
    assert_eq!(found, Some(pkg_path.clone()));
    assert_eq!(rest, vec![zip_url, deep_link]);

    let _pending_guard = PendingQueueGuard::lock();
    store_pending_path(pkg_path.clone());
    assert_eq!(take_pending_path(), Some(pkg_path));
    assert_eq!(take_pending_path(), None);
}

#[test]
fn collects_and_reads_multiple_fuyu_packages_with_dedup_and_limits() {
    let temp = TempDir::new("batch");
    let first = temp.path().join("base.fuyu");
    let second = temp.path().join("child.fuyu");
    let non_fuyu = temp.path().join("readme.txt");
    fs::write(&first, b"PK\x03\x04base").unwrap();
    fs::write(&second, b"PK\x03\x04child").unwrap();
    fs::write(&non_fuyu, b"hello").unwrap();

    let found = find_all_in_args(["--flag", "base.fuyu", "readme.txt", "child.fuyu", "base.fuyu"], Some(temp.path()));
    assert_eq!(found, vec![first.clone(), second.clone()]);

    let url1 = reqwest::Url::from_file_path(&first).unwrap();
    let url2 = reqwest::Url::from_file_path(&second).unwrap();
    let other = reqwest::Url::parse("fuyu://plugin/demo/open").unwrap();
    let (urls_found, rest) = split_all_opened_urls(&[url1, other.clone(), url2]);
    assert_eq!(urls_found, vec![first.clone(), second.clone()]);
    assert_eq!(rest, vec![other]);

    {
        let _pending_guard = PendingQueueGuard::lock();
        enqueue_pending_paths(vec![first.clone(), second.clone(), first.clone()]);
        assert_eq!(take_pending_paths(), vec![first.clone(), second.clone()]);
        assert!(take_pending_paths().is_empty());
    }

    let pkgs = read_package_files(&[first.clone(), second.clone(), first.clone()]).unwrap();
    assert_eq!(pkgs.len(), 2);
    assert_eq!(pkgs[0].file_name, "base.fuyu");
    assert_eq!(pkgs[1].file_name, "child.fuyu");

    let bad = read_package_files(&[first.clone(), non_fuyu]).unwrap_err();
    assert!(bad.contains(".fuyu"), "unexpected error: {bad}");

    let too_many: Vec<PathBuf> = (0..=MAX_BATCH_PACKAGES).map(|i| temp.path().join(format!("p{i}.fuyu"))).collect();
    let err = read_package_files(&too_many).unwrap_err();
    assert!(err.contains(&MAX_BATCH_PACKAGES.to_string()), "unexpected error: {err}");
}

#[test]
fn legacy_take_pending_path_drains_remaining_queue_so_old_packages_never_surface_later() {
    let temp = TempDir::new("drain");
    let a = temp.path().join("a.fuyu");
    let b = temp.path().join("b.fuyu");
    fs::write(&a, b"PK\x03\x04a").unwrap();
    fs::write(&b, b"PK\x03\x04b").unwrap();

    let _pending_guard = PendingQueueGuard::lock();
    enqueue_pending_paths(vec![a.clone(), b]);
    assert_eq!(take_pending_path(), Some(a));
    assert!(take_pending_paths().is_empty());
}

#[test]
fn pending_package_take_rejects_untrusted_windows_without_consuming_queue() {
    let temp = TempDir::new("window-gate");
    let a = temp.path().join("a.fuyu");
    let b = temp.path().join("b.fuyu");
    fs::write(&a, b"PK\x03\x04a").unwrap();
    fs::write(&b, b"PK\x03\x04b").unwrap();

    let _pending_guard = PendingQueueGuard::lock();
    enqueue_pending_paths(vec![a.clone(), b.clone()]);
    for rejected in ["plugin-window-1", "island", "main", "", "Settings", "Onboarding"] {
        assert!(take_pending_paths_for_window(rejected).is_err(), "expected {rejected} to be rejected");
        assert!(take_pending_path_for_window(rejected).is_err(), "expected {rejected} to be rejected");
    }
    assert_eq!(take_pending_paths_for_window("settings").unwrap(), vec![a.clone(), b.clone()]);
    assert!(take_pending_paths_for_window("onboarding").unwrap().is_empty());

    enqueue_pending_paths(vec![a.clone(), b]);
    assert_eq!(take_pending_path_for_window("onboarding").unwrap(), Some(a));
    assert!(take_pending_paths_for_window("settings").unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn rejects_symbolic_link_plugin_packages() {
    use std::os::unix::fs::symlink;

    let temp = TempDir::new("symlink");
    let secret = temp.path().join("secret.txt");
    let link = temp.path().join("disguised.fuyu");
    fs::write(&secret, b"sensitive-content").unwrap();
    symlink(&secret, &link).unwrap();

    assert_eq!(validate_package_file(&link), None);
    let err_one = read_package_file(&link).unwrap_err();
    assert!(err_one.to_ascii_lowercase().contains("symbolic link"), "unexpected error: {err_one}");
    let err_many = read_package_files(&[link]).unwrap_err();
    assert!(err_many.to_ascii_lowercase().contains("symbolic link"), "unexpected error: {err_many}");
}
