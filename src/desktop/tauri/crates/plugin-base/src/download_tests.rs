use std::{
    fs::{self, File},
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;

use super::{
    import_node_archive, installed_node, is_too_slow, parse_archive_identity,
    parse_content_range_start, prepare_node, runtime_dir, should_retry_range, ArchiveKind,
    DownloadError, FailureCause, ImportError, NodeArchive, NodeDownload, MARKER,
    MIN_DOWNLOAD_BYTES_PER_SEC,
};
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

fn spawn_mock_server<F>(max_requests: usize, handler: F) -> (String, thread::JoinHandle<()>)
where
    F: Fn(&str, usize, &mut std::net::TcpStream) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        for index in 0..max_requests {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut req_buf = vec![0u8; 4096];
            let read = stream.read(&mut req_buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..read]).into_owned();
            handler(&req, index, &mut stream);
        }
    });
    (format!("http://{addr}"), handle)
}

fn header_range_start(req: &str) -> Option<usize> {
    req.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.eq_ignore_ascii_case("range") {
            return None;
        }
        let start = value.trim().strip_prefix("bytes=")?.split('-').next()?;
        start.parse::<usize>().ok()
    })
}

fn write_ok_response(stream: &mut std::net::TcpStream, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

#[test]
fn parses_content_range_and_decides_range_retry() {
    assert_eq!(parse_content_range_start("bytes 0-99/200"), Some(0));
    assert_eq!(parse_content_range_start("bytes 1024-2047/2048"), Some(1024));
    assert_eq!(parse_content_range_start("bytes 512-1023/*"), Some(512));
    assert_eq!(parse_content_range_start("items 0-10/20"), None);
    assert_eq!(parse_content_range_start("bytes */200"), None);

    assert!(should_retry_range(100, Some(200), 0));
    assert!(!should_retry_range(0, Some(200), 0));
    assert!(!should_retry_range(200, Some(200), 0));
    assert!(!should_retry_range(100, Some(200), 1));
    assert!(should_retry_range(100, None, 0));
}

#[test]
fn detects_trickling_downloads_only_after_grace_window() {
    let grace = Duration::from_secs(20);
    assert!(!is_too_slow(1, Duration::from_secs(19), MIN_DOWNLOAD_BYTES_PER_SEC, grace));
    assert!(is_too_slow(100, Duration::from_secs(20), MIN_DOWNLOAD_BYTES_PER_SEC, grace));
    assert!(is_too_slow(
        MIN_DOWNLOAD_BYTES_PER_SEC * 20 - 1,
        Duration::from_secs(20),
        MIN_DOWNLOAD_BYTES_PER_SEC,
        grace
    ));
    assert!(!is_too_slow(
        MIN_DOWNLOAD_BYTES_PER_SEC * 20,
        Duration::from_secs(20),
        MIN_DOWNLOAD_BYTES_PER_SEC,
        grace
    ));
    assert!(!is_too_slow(0, Duration::from_secs(60), 0, grace));
}

#[test]
fn prepare_node_moves_on_from_a_mirror_that_never_answers() {
    let dir = TempDir::new("silent");
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap();
    let mut download = download_for_zip("node-v26.13.1-win-x64.zip", "a".repeat(64));
    download.sources = vec![format!("http://{address}/first"), format!("http://{address}/second")];
    download.read_timeout = Duration::from_millis(200);
    let error = prepare_node(&dir.0.join("home"), &download, &mut |_| {}).unwrap_err();
    let DownloadError::Sources(attempts) = error else { panic!("{error}") };
    let tried: Vec<&str> = attempts.iter().map(|attempt| attempt.url.as_str()).collect();
    assert_eq!(tried, [download.url(&download.sources[0]), download.url(&download.sources[1])]);
}

#[test]
fn prepare_node_falls_back_on_5xx_truncated_and_tampered_mirrors() {
    let dir = TempDir::new("fallback");
    let archive_path = dir.0.join("good.zip");
    let sha = write_zip(&archive_path, &[("node-v26.13.1-win-x64/node.exe", b"good-node-binary-payload")]);
    let good_bytes = fs::read(&archive_path).unwrap();

    let (bad_503, h_503) = spawn_mock_server(1, |_req, _idx, stream| {
        let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy");
    });

    let half_bytes = good_bytes.clone();
    let (truncated_no_resume, h_trunc) = spawn_mock_server(2, move |req, idx, stream| {
        if idx == 0 {
            let cut = half_bytes.len() / 2;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                half_bytes.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&half_bytes[..cut]);
            let _ = stream.flush();
        } else {
            assert!(header_range_start(req).is_some(), "expected Range resume request: {req}");
            let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });

    let (tampered, h_tampered) = spawn_mock_server(1, |_req, _idx, stream| {
        write_ok_response(stream, b"tampered-bytes");
    });

    let ok_bytes = good_bytes.clone();
    let (good_mirror, h_good) = spawn_mock_server(1, move |_req, _idx, stream| {
        write_ok_response(stream, &ok_bytes);
    });

    let mut download = download_for_zip("node-v26.13.1-win-x64.zip", sha.clone());
    download.sources = vec![bad_503, truncated_no_resume, tampered, good_mirror];

    let data_dir = dir.0.join("home");
    let mut saw_progress = false;
    let exe = prepare_node(&data_dir, &download, &mut |_| {
        saw_progress = true;
    })
    .unwrap();
    for handle in [h_503, h_trunc, h_tampered, h_good] {
        let _ = handle.join();
    }
    assert!(saw_progress);
    assert_eq!(fs::read(&exe).unwrap(), b"good-node-binary-payload");
    assert_eq!(installed_node(&data_dir, &download), Some(exe));
}

#[test]
fn prepare_node_resumes_truncated_download_via_http_range() {
    let dir = TempDir::new("resume");
    let archive_path = dir.0.join("resumed.zip");
    let sha = write_zip(&archive_path, &[("node-v26.13.1-win-x64/node.exe", b"resumed-node-binary-content")]);
    let full_bytes = fs::read(&archive_path).unwrap();
    let split = full_bytes.len() / 2;
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = Arc::clone(&calls);
    let body_ref = full_bytes.clone();

    let (resumable, handle) = spawn_mock_server(2, move |req, idx, stream| {
        calls_ref.fetch_add(1, Ordering::SeqCst);
        if idx == 0 {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body_ref.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body_ref[..split]);
            let _ = stream.flush();
        } else {
            let start = header_range_start(req).unwrap();
            assert_eq!(start, split);
            let rest = &body_ref[start..];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                start,
                body_ref.len() - 1,
                body_ref.len(),
                rest.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(rest);
            let _ = stream.flush();
        }
    });

    let mut download = download_for_zip("node-v26.13.1-win-x64.zip", sha);
    download.sources = vec![resumable];
    download.read_timeout = Duration::from_secs(2);

    let exe = prepare_node(&dir.0.join("home"), &download, &mut |_| {}).unwrap();
    let _ = handle.join();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(&exe).unwrap(), b"resumed-node-binary-content");
}

#[test]
fn prepare_node_reports_node_download_stage_when_all_sources_fail() {
    let dir = TempDir::new("all-fail");
    let (bad_a, h_a) = spawn_mock_server(1, |_req, _idx, stream| {
        let _ = stream.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });
    let (bad_b, h_b) = spawn_mock_server(1, |_req, _idx, stream| {
        let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });
    let mut download = download_for_zip("node-v26.13.1-win-x64.zip", "a".repeat(64));
    download.sources = vec![bad_a, bad_b];
    let error = prepare_node(&dir.0.join("home"), &download, &mut |_| {}).unwrap_err();
    let _ = h_a.join();
    let _ = h_b.join();
    assert_eq!(error.cause(), FailureCause::Network);
    assert_eq!(error.stage(), "node-download");
    assert!(matches!(error, DownloadError::Sources(ref attempts) if attempts.len() == 2));
}
