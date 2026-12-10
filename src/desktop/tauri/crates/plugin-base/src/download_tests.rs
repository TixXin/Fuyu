use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;

use super::{import_node_archive, installed_node, parse_archive_identity, runtime_dir, ArchiveKind, ImportError, NodeArchive, NodeDownload, MARKER};
use crate::node::NodeVersion;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir().join(format!("fuyu-node-import-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sha256_file(path: &Path) -> String {
    let bytes = fs::read(path).unwrap();
    Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) -> String {
    let file = File::create(path).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap();
    sha256_file(path)
}

fn download_for_zip(file: &str, sha256: String) -> NodeDownload {
    NodeDownload {
        version: NodeVersion(26, 13, 1),
        archive: NodeArchive { file: file.into(), sha256, kind: ArchiveKind::Zip, exe: "node.exe".into() },
        sources: vec!["https://nodejs.org/dist".into()],
        proxy: None,
        max_bytes: 200 << 20,
        connect_timeout: Duration::from_secs(5),
        read_timeout: Duration::from_secs(5),
    }
}

fn download_for_tar_xz(file: &str, sha256: String) -> NodeDownload {
    NodeDownload {
        version: NodeVersion(26, 13, 1),
        archive: NodeArchive { file: file.into(), sha256, kind: ArchiveKind::TarXz, exe: "bin/node".into() },
        sources: vec!["https://nodejs.org/dist".into()],
        proxy: None,
        max_bytes: 200 << 20,
        connect_timeout: Duration::from_secs(5),
        read_timeout: Duration::from_secs(5),
    }
}

#[test]
fn parses_official_node_archive_identities() {
    assert_eq!(parse_archive_identity("node-v26.13.1-win-x64.zip"), Some(("26.13.1".into(), "win-x64".into())));
    assert_eq!(parse_archive_identity("node-v26.13.1-darwin-arm64.tar.xz"), Some(("26.13.1".into(), "darwin-arm64".into())));
    assert_eq!(parse_archive_identity("node-v22.15.0-linux-x64.tar.gz"), Some(("22.15.0".into(), "linux-x64".into())));
    assert_eq!(parse_archive_identity("custom-archive.zip"), None);
    assert_eq!(parse_archive_identity("node-vabc-win-x64.zip"), None);
}

#[test]
fn imports_valid_zip_places_marker_and_removes_older_versions() {
    let dir = TempDir::new("ok");
    let data_dir = dir.0.join("home");
    let old_dir = runtime_dir(&data_dir).join("node-v22.15.0");
    fs::create_dir_all(&old_dir).unwrap();
    fs::write(old_dir.join("node.exe"), b"old").unwrap();

    let archive = dir.0.join("node-v26.13.1-win-x64.zip");
    let sha = write_zip(&archive, &[("node-v26.13.1-win-x64/node.exe", b"fake-node-binary")]);
    let download = download_for_zip("node-v26.13.1-win-x64.zip", sha.clone());

    let installed = import_node_archive(&data_dir, &archive, &download).unwrap();
    assert_eq!(installed, download.install_dir(&data_dir).join("node.exe"));
    assert_eq!(fs::read(&installed).unwrap(), b"fake-node-binary");
    assert_eq!(fs::read_to_string(download.install_dir(&data_dir).join(MARKER)).unwrap(), sha);
    assert_eq!(installed_node(&data_dir, &download), Some(installed));
    assert!(!old_dir.exists());

    let renamed = dir.0.join("copied-from-usb.zip");
    fs::copy(&archive, &renamed).unwrap();
    let again = import_node_archive(&data_dir, &renamed, &download).unwrap();
    assert_eq!(installed_node(&data_dir, &download), Some(again));
}

#[test]
fn rejects_wrong_version_before_hashing() {
    let dir = TempDir::new("wrong-ver");
    let archive = dir.0.join("node-v22.15.0-win-x64.zip");
    write_zip(&archive, &[("node-v22.15.0-win-x64/node.exe", b"old")]);
    let download = download_for_zip("node-v26.13.1-win-x64.zip", "a".repeat(64));

    let error = import_node_archive(&dir.0.join("home"), &archive, &download).unwrap_err();
    assert_eq!(error, ImportError::WrongVersion { expected: "26.13.1".into(), found: "22.15.0".into() });
}

#[test]
fn rejects_wrong_platform_for_both_windows_and_macos() {
    let dir = TempDir::new("wrong-platform");
    let mac_archive = dir.0.join("node-v26.13.1-darwin-arm64.tar.xz");
    fs::write(&mac_archive, b"\xfd7zXZ\x00dummy").unwrap();
    let win_download = download_for_zip("node-v26.13.1-win-x64.zip", "a".repeat(64));
    assert_eq!(
        import_node_archive(&dir.0.join("home"), &mac_archive, &win_download).unwrap_err(),
        ImportError::WrongPlatform { expected: "win-x64".into(), found: "darwin-arm64".into() }
    );

    let arm_archive = dir.0.join("node-v26.13.1-win-arm64.zip");
    write_zip(&arm_archive, &[("node-v26.13.1-win-arm64/node.exe", b"arm")]);
    assert_eq!(
        import_node_archive(&dir.0.join("home"), &arm_archive, &win_download).unwrap_err(),
        ImportError::WrongPlatform { expected: "win-x64".into(), found: "win-arm64".into() }
    );

    let mac_download = download_for_tar_xz("node-v26.13.1-darwin-arm64.tar.xz", "b".repeat(64));
    assert_eq!(
        import_node_archive(&dir.0.join("home"), &arm_archive, &mac_download).unwrap_err(),
        ImportError::WrongPlatform { expected: "darwin-arm64".into(), found: "win-arm64".into() }
    );
}

#[test]
fn rejects_tampered_valid_archive_with_hash_mismatch() {
    let dir = TempDir::new("tampered");
    let archive = dir.0.join("node-v26.13.1-win-x64.zip");
    let actual = write_zip(&archive, &[("node-v26.13.1-win-x64/node.exe", b"tampered")]);
    let expected = "f".repeat(64);
    let download = download_for_zip("node-v26.13.1-win-x64.zip", expected.clone());

    let error = import_node_archive(&dir.0.join("home"), &archive, &download).unwrap_err();
    assert_eq!(error, ImportError::HashMismatch { expected, actual });

    let mac_archive = dir.0.join("node-v26.13.1-darwin-arm64.tar.xz");
    fs::write(&mac_archive, b"\xfd7zXZ\x00not-matching-payload").unwrap();
    let mac_actual = sha256_file(&mac_archive);
    let mac_expected = "e".repeat(64);
    let mac_download = download_for_tar_xz("node-v26.13.1-darwin-arm64.tar.xz", mac_expected.clone());
    assert_eq!(
        import_node_archive(&dir.0.join("home"), &mac_archive, &mac_download).unwrap_err(),
        ImportError::HashMismatch { expected: mac_expected, actual: mac_actual }
    );
}

#[test]
fn rejects_broken_empty_truncated_or_missing_entry_archives() {
    let dir = TempDir::new("broken");
    let download = download_for_zip("node-v26.13.1-win-x64.zip", "a".repeat(64));

    let plain = dir.0.join("notes.txt");
    fs::write(&plain, b"not an archive").unwrap();
    assert!(matches!(import_node_archive(&dir.0.join("home"), &plain, &download), Err(ImportError::Broken(_))));

    let empty = dir.0.join("empty.zip");
    fs::write(&empty, b"").unwrap();
    assert!(matches!(import_node_archive(&dir.0.join("home"), &empty, &download), Err(ImportError::Broken(_))));

    let truncated = dir.0.join("node-v26.13.1-win-x64.zip");
    fs::write(&truncated, b"PK\x03\x04truncated-garbage").unwrap();
    assert!(matches!(import_node_archive(&dir.0.join("home"), &truncated, &download), Err(ImportError::Broken(_))));

    let mac_wrong_magic = dir.0.join("node-v26.13.1-darwin-arm64.tar.xz");
    fs::write(&mac_wrong_magic, b"not-xz-header").unwrap();
    let mac_download = download_for_tar_xz("node-v26.13.1-darwin-arm64.tar.xz", "b".repeat(64));
    assert!(matches!(import_node_archive(&dir.0.join("home"), &mac_wrong_magic, &mac_download), Err(ImportError::Broken(_))));

    let missing_exe = dir.0.join("missing-entry.zip");
    let sha = write_zip(&missing_exe, &[("node-v26.13.1-win-x64/README.md", b"no node")]);
    let matching = download_for_zip("node-v26.13.1-win-x64.zip", sha);
    assert!(matches!(import_node_archive(&dir.0.join("home"), &missing_exe, &matching), Err(ImportError::Broken(_))));
}

#[test]
fn reports_disk_error_when_runtime_directory_cannot_be_written() {
    let dir = TempDir::new("disk");
    let data_dir = dir.0.join("home");
    fs::create_dir_all(&data_dir).unwrap();
    fs::write(runtime_dir(&data_dir), b"blocking-file").unwrap();

    let archive = dir.0.join("node-v26.13.1-win-x64.zip");
    let sha = write_zip(&archive, &[("node-v26.13.1-win-x64/node.exe", b"node")]);
    let download = download_for_zip("node-v26.13.1-win-x64.zip", sha);

    let error = import_node_archive(&data_dir, &archive, &download).unwrap_err();
    assert!(matches!(error, ImportError::Disk { action: "create", .. }), "unexpected: {error:?}");
}
