use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    task::Poll,
    thread,
    time::Duration,
};

use base64::Engine;
use ring::signature::{Ed25519KeyPair, KeyPair};

use super::*;
use crate::system::download_mirrors::{race, Source};

async fn download_to_disk<C, D>(request: DownloadRequest<'_>, on_chunk: C, on_finish: D) -> Result<StagedDownload, StageError>
where
    C: FnMut(usize, Option<u64>),
    D: FnOnce(),
{
    super::download_to_disk(request, &Lane::solo(), &KeptPart::default(), on_chunk, on_finish).await
}

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

const SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

fn blake2b_512(input: &[u8]) -> [u8; 64] {
    let mut h = BLAKE2B_IV;
    h[0] ^= 0x01010000 ^ 64;

    let mut compress = |block: &[u8; 128], t: u128, last: bool| {
        let mut m = [0u64; 16];
        for (index, chunk) in block.as_chunks::<8>().0.iter().enumerate() {
            m[index] = u64::from_le_bytes(*chunk);
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(&BLAKE2B_IV);
        v[12] ^= t as u64;
        v[13] ^= (t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        for round in SIGMA {
            let g = |v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64| {
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
                v[d] = (v[d] ^ v[a]).rotate_right(32);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(24);
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
                v[d] = (v[d] ^ v[a]).rotate_right(16);
                v[c] = v[c].wrapping_add(v[d]);
                v[b] = (v[b] ^ v[c]).rotate_right(63);
            };
            g(&mut v, 0, 4, 8, 12, m[round[0]], m[round[1]]);
            g(&mut v, 1, 5, 9, 13, m[round[2]], m[round[3]]);
            g(&mut v, 2, 6, 10, 14, m[round[4]], m[round[5]]);
            g(&mut v, 3, 7, 11, 15, m[round[6]], m[round[7]]);
            g(&mut v, 0, 5, 10, 15, m[round[8]], m[round[9]]);
            g(&mut v, 1, 6, 11, 12, m[round[10]], m[round[11]]);
            g(&mut v, 2, 7, 8, 13, m[round[12]], m[round[13]]);
            g(&mut v, 3, 4, 9, 14, m[round[14]], m[round[15]]);
        }
        for i in 0..8 {
            h[i] ^= v[i] ^ v[i + 8];
        }
    };

    let mut offset = 0usize;
    let mut total: u128 = 0;
    while input.len().saturating_sub(offset) > 128 {
        let block: &[u8; 128] = input[offset..offset + 128].try_into().unwrap();
        offset += 128;
        total += 128;
        compress(block, total, false);
    }
    let mut final_block = [0u8; 128];
    let remaining = &input[offset..];
    final_block[..remaining.len()].copy_from_slice(remaining);
    total += remaining.len() as u128;
    compress(&final_block, total, true);

    let mut out = [0u8; 64];
    for (index, word) in h.iter().enumerate() {
        out[index * 8..(index + 1) * 8].copy_from_slice(&word.to_le_bytes());
    }
    out
}

fn make_keypair_and_signature(
    payload: &[u8],
    trusted_comment: &str,
    prehashed: bool,
) -> (String, String) {
    let seed = [0x42u8; 32];
    let keypair = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
    let key_id = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];

    let mut pub_bin = Vec::with_capacity(42);
    pub_bin.extend_from_slice(b"Ed");
    pub_bin.extend_from_slice(&key_id);
    pub_bin.extend_from_slice(keypair.public_key().as_ref());
    let pub_text = format!(
        "untrusted comment: test minisign public key\n{}",
        base64::engine::general_purpose::STANDARD.encode(&pub_bin)
    );
    let pubkey_b64 = base64::engine::general_purpose::STANDARD.encode(pub_text.as_bytes());

    let sig_raw = if prehashed {
        let hash = blake2b_512(payload);
        keypair.sign(&hash)
    } else {
        keypair.sign(payload)
    };
    let mut sig_bin = Vec::with_capacity(74);
    sig_bin.extend_from_slice(if prehashed { b"ED" } else { b"Ed" });
    sig_bin.extend_from_slice(&key_id);
    sig_bin.extend_from_slice(sig_raw.as_ref());

    let mut global_input = Vec::with_capacity(64 + trusted_comment.len());
    global_input.extend_from_slice(sig_raw.as_ref());
    global_input.extend_from_slice(trusted_comment.as_bytes());
    let global_sig = keypair.sign(&global_input);

    let sig_text = format!(
        "untrusted comment: test signature\n{}\ntrusted comment: {trusted_comment}\n{}",
        base64::engine::general_purpose::STANDARD.encode(&sig_bin),
        base64::engine::general_purpose::STANDARD.encode(global_sig.as_ref()),
    );
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig_text.as_bytes());
    (pubkey_b64, sig_b64)
}

fn serve_once(payload: Vec<u8>) -> (String, thread::JoinHandle<()>) {
    serve_once_with(payload, true)
}

fn serve_once_with(payload: Vec<u8>, with_length: bool) -> (String, thread::JoinHandle<()>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/update.tar.gz", server.server_addr());
    let handle = thread::spawn(move || {
        if let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(10)) {
            let threshold = if with_length { payload.len() + 1 } else { 0 };
            let response = tiny_http::Response::from_data(payload).with_chunked_threshold(threshold);
            let _ = request.respond(response);
        }
    });
    (url, handle)
}

fn temp_staged_dir(label: &str) -> PathBuf {
    let mut rand = [0u8; 4];
    getrandom::fill(&mut rand).unwrap();
    let suffix = u32::from_le_bytes(rand);
    let dir = std::env::temp_dir().join(format!("fuyu-staged-test-{label}-{}-{suffix}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn part_file_sizes(dir: &Path) -> Vec<u64> {
    fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(PART_PREFIX) && name.ends_with(PART_SUFFIX))
        })
        .filter_map(|entry| fs::File::open(entry.path()).and_then(|file| file.metadata()).ok().map(|meta| meta.len()))
        .collect()
}

fn make_payload(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| ((i * 31 + 17) & 0xff) as u8).collect()
}

#[test]
fn streaming_download_writes_to_disk_incrementally_without_holding_full_package() {
    assert!(std::mem::size_of::<StagedPackage>() < 256);

    let payload = make_payload(2 * 1024 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let (url, server) = serve_once(payload.clone());
    let dir = temp_staged_dir("streaming");

    let seen_bytes = Arc::new(AtomicUsize::new(0));
    let observed_disk_growth_mid_download = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));

    let seen_clone = Arc::clone(&seen_bytes);
    let mid_clone = Arc::clone(&observed_disk_growth_mid_download);
    let dir_clone = dir.clone();
    let finished_clone = Arc::clone(&finished);

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let result = rt
        .block_on(download_to_disk(
            DownloadRequest {
                url: &url,
                signature: &signature,
                pubkey: &pubkey,
                announced_version: "1.2.3",
                require_signed_version: true,
                max_bytes: MAX_PACKAGE_BYTES,
                headers: &[],
                timeout: Some(Duration::from_secs(10)),
                proxy: None,
                no_proxy: true,
                dangerous_accept_invalid_certs: false,
                dangerous_accept_invalid_hostnames: false,
                staged_dir: &dir,
            },
            move |chunk_len, content_length| {
                assert_eq!(content_length, Some(payload.len() as u64));
                let received = seen_clone.fetch_add(chunk_len, Ordering::SeqCst) + chunk_len;
                if received >= 256 * 1024 && received < payload.len() {
                    let sizes = part_file_sizes(&dir_clone);
                    if sizes.iter().any(|&size| size >= 64 * 1024) {
                        mid_clone.store(true, Ordering::SeqCst);
                    }
                }
            },
            move || {
                finished_clone.store(true, Ordering::SeqCst);
            },
        ))
        .unwrap();

    server.join().unwrap();
    assert!(finished.load(Ordering::SeqCst));
    assert_eq!(seen_bytes.load(Ordering::SeqCst), 2 * 1024 * 1024);
    assert!(
        observed_disk_growth_mid_download.load(Ordering::SeqCst),
        "chunks must flush to disk while downloading instead of buffering the whole archive in memory"
    );
    assert_eq!(result.verification, VerificationMode::Streaming);
    assert_eq!(result.package.size(), (2 * 1024 * 1024) as u64);

    let staged_path = result.package.path().to_path_buf();
    assert!(staged_path.is_file());
    assert_eq!(result.package.read_verified().unwrap(), make_payload(2 * 1024 * 1024));

    drop(result);
    assert!(!staged_path.exists(), "dropping StagedPackage must delete the staged file");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tampered_download_and_version_mismatch_fail_and_remove_temp_file() {
    let payload = make_payload(128 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let mut tampered = payload.clone();
    tampered[4096] ^= 0x01;

    let (url, server) = serve_once(tampered);
    let dir = temp_staged_dir("tampered");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let err = rt
        .block_on(download_to_disk(
            DownloadRequest {
                url: &url,
                signature: &signature,
                pubkey: &pubkey,
                announced_version: "1.2.3",
                require_signed_version: true,
                max_bytes: MAX_PACKAGE_BYTES,
                headers: &[],
                timeout: Some(Duration::from_secs(10)),
                proxy: None,
                no_proxy: true,
                dangerous_accept_invalid_certs: false,
                dangerous_accept_invalid_hostnames: false,
                staged_dir: &dir,
            },
            |_, _| {},
            || {},
        ))
        .unwrap_err();
    server.join().unwrap();
    assert!(matches!(err, StageError::Signature(_)));
    assert!(part_file_sizes(&dir).is_empty());

    let (url2, server2) = serve_once(payload);
    let err2 = rt
        .block_on(download_to_disk(
            DownloadRequest {
                url: &url2,
                signature: &signature,
                pubkey: &pubkey,
                announced_version: "1.2.4",
                require_signed_version: true,
                max_bytes: MAX_PACKAGE_BYTES,
                headers: &[],
                timeout: Some(Duration::from_secs(10)),
                proxy: None,
                no_proxy: true,
                dangerous_accept_invalid_certs: false,
                dangerous_accept_invalid_hostnames: false,
                staged_dir: &dir,
            },
            |_, _| {},
            || {},
        ))
        .unwrap_err();
    server2.join().unwrap();
    assert!(matches!(err2, StageError::Signature(_)));
    assert!(part_file_sizes(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_package_that_cannot_be_written_blames_the_disk_and_not_the_network() {
    let payload = make_payload(4 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let (url, server) = serve_once(payload);
    let dir = temp_staged_dir("unwritable");
    fs::create_dir_all(&dir).unwrap();
    let blocked = dir.join("taken");
    fs::write(&blocked, b"a file where the folder should be").unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let error = rt
        .block_on(download_to_disk(
            DownloadRequest {
                url: &url,
                signature: &signature,
                pubkey: &pubkey,
                announced_version: "1.2.3",
                require_signed_version: false,
                headers: &[],
                timeout: Some(Duration::from_secs(10)),
                proxy: None,
                no_proxy: true,
                dangerous_accept_invalid_certs: false,
                dangerous_accept_invalid_hostnames: false,
                staged_dir: &blocked,
                max_bytes: MAX_PACKAGE_BYTES,
            },
            |_, _| {},
            || {},
        ))
        .unwrap_err();
    server.join().unwrap();
    let attempts = vec![
        ("GitHub", Failure::new(FailureKind::Timeout, "timed out")),
        ("gh-proxy.org", error.to_failure()),
    ];
    let shown = crate::system::download_mirrors::Exhausted { attempts }.to_user_error("Fuyu 1.2.3");
    assert_eq!(shown.code(), "download.storage");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_signature_verifies_and_read_verified_detects_disk_tampering() {
    let payload = make_payload(96 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", false);
    let (url, server) = serve_once(payload.clone());
    let dir = temp_staged_dir("legacy");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let staged = rt
        .block_on(download_to_disk(
            DownloadRequest {
                url: &url,
                signature: &signature,
                pubkey: &pubkey,
                announced_version: "1.2.3",
                require_signed_version: false,
                max_bytes: MAX_PACKAGE_BYTES,
                headers: &[],
                timeout: Some(Duration::from_secs(10)),
                proxy: None,
                no_proxy: true,
                dangerous_accept_invalid_certs: false,
                dangerous_accept_invalid_hostnames: false,
                staged_dir: &dir,
            },
            |_, _| {},
            || {},
        ))
        .unwrap();
    server.join().unwrap();
    assert_eq!(staged.verification, VerificationMode::Legacy);
    assert_eq!(staged.package.read_verified().unwrap(), payload);

    let mut mutated = fs::read(staged.package.path()).unwrap();
    mutated[0] ^= 0xff;
    fs::write(staged.package.path(), &mutated).unwrap();
    assert!(staged.package.read_verified().is_err());

    drop(staged);
    assert!(part_file_sizes(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cleanup_staged_dir_removes_only_stale_part_files() {
    let dir = temp_staged_dir("cleanup");
    let stale = dir.join("pkg-1.2.3-deadbeef.part");
    let keep = dir.join("notes.txt");
    let nested = dir.join("pkg-dir.part");
    fs::write(&stale, b"stale").unwrap();
    fs::write(&keep, b"keep").unwrap();
    fs::create_dir_all(&nested).unwrap();

    cleanup_staged_dir(&dir);

    assert!(!stale.exists());
    assert!(keep.is_file());
    assert!(nested.is_dir());
    let _ = fs::remove_dir_all(&dir);
}

fn request<'a>(
    url: &'a str,
    signature: &'a str,
    pubkey: &'a str,
    announced_version: &'a str,
    max_bytes: u64,
    dir: &'a Path,
) -> DownloadRequest<'a> {
    DownloadRequest {
        url,
        signature,
        pubkey,
        announced_version,
        require_signed_version: true,
        max_bytes,
        headers: &[],
        timeout: Some(Duration::from_secs(10)),
        proxy: None,
        no_proxy: true,
        dangerous_accept_invalid_certs: false,
        dangerous_accept_invalid_hostnames: false,
        staged_dir: dir,
    }
}

#[test]
fn a_signature_without_a_version_is_refused_before_downloading_when_one_is_required() {
    let payload = make_payload(16 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tfile:old.tar.gz", true);
    let dir = temp_staged_dir("unversioned");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let err = rt
        .block_on(download_to_disk(
            request("http://127.0.0.1:9/never-contacted", &signature, &pubkey, "99.0.0", MAX_PACKAGE_BYTES, &dir),
            |_, _| panic!("nothing may be downloaded"),
            || {},
        ))
        .unwrap_err();
    assert!(matches!(err, StageError::Signature(_)), "{err}");
    assert!(part_file_sizes(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_old_signed_package_announced_as_a_newer_version_is_refused_before_downloading() {
    let payload = make_payload(16 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tfile:a.tar.gz\tversion:0.3.11", true);
    let dir = temp_staged_dir("downgrade");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let err = rt
        .block_on(download_to_disk(
            request("http://127.0.0.1:9/never-contacted", &signature, &pubkey, "99.0.0", MAX_PACKAGE_BYTES, &dir),
            |_, _| panic!("nothing may be downloaded"),
            || {},
        ))
        .unwrap_err();
    assert!(matches!(err, StageError::Signature(_)), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_download_over_the_size_limit_stops_and_leaves_no_file() {
    let payload = make_payload(256 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let dir = temp_staged_dir("too-large");
    for with_length in [true, false] {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (url, server) = serve_once_with(payload.clone(), with_length);
        let err = rt
            .block_on(download_to_disk(request(&url, &signature, &pubkey, "1.2.3", 64 * 1024, &dir), |_, _| {}, || {}))
            .unwrap_err();
        drop(rt);
        server.join().unwrap();
        assert!(matches!(err, StageError::TooLarge(65536)), "with_length={with_length}: {err}");
        assert!(part_file_sizes(&dir).is_empty(), "with_length={with_length}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_source_that_stops_after_its_headers_gives_way_and_leaves_no_file_behind() {
    use std::io::{Read, Write};

    let payload = make_payload(512 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let stuck = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let stuck_url = format!("http://{}/update.tar.gz", stuck.local_addr().unwrap());
    let stuck_server = thread::spawn(move || {
        let (mut stream, _) = stuck.accept().unwrap();
        let _ = stream.read(&mut [0u8; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 524288\r\n\r\nonly the start");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = stream.read(&mut [0u8; 16]);
    });
    let (good_url, good_server) = serve_once(payload.clone());
    let dir = temp_staged_dir("raced");
    let kept = KeptPart::default();
    let sources = vec![Source { name: "GitHub", url: stuck_url }, Source { name: "gh-proxy.org", url: good_url }];

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (staged, name) = runtime
        .block_on(race(sources, true, |_: &StageError| false, |source, lane| {
            let (signature, pubkey, dir, kept) = (&signature, &pubkey, &dir, &kept);
            async move {
                super::download_to_disk(request(&source.url, signature, pubkey, "1.2.3", MAX_PACKAGE_BYTES, dir), &lane, kept, |_, _| {}, || {}).await
            }
        }))
        .unwrap();
    good_server.join().unwrap();
    stuck_server.join().unwrap();

    assert_eq!(name, "gh-proxy.org");
    assert_eq!(staged.package.read_verified().unwrap(), payload);
    assert_eq!(part_file_sizes(&dir), vec![payload.len() as u64]);
    drop(staged);
    let _ = fs::remove_dir_all(&dir);
}

fn serve_after(delay: Duration, payload: Vec<u8>) -> (String, Arc<AtomicUsize>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/update.tar.gz", server.server_addr());
    let asked = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&asked);
    thread::spawn(move || {
        while let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(10)) {
            seen.fetch_add(1, Ordering::SeqCst);
            thread::sleep(delay);
            let _ = request.respond(tiny_http::Response::from_data(payload.clone()));
        }
    });
    (url, asked)
}

#[test]
fn a_small_error_page_does_not_push_a_slow_direct_download_aside() {
    let payload = make_payload(256 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let (direct_url, direct_asked) = serve_after(Duration::from_secs(3), payload.clone());
    let (page_url, page_asked) = serve_after(Duration::ZERO, b"<html>not found</html>".repeat(200));
    let dir = temp_staged_dir("error-page");
    let kept = KeptPart::default();
    let sources = vec![Source { name: "GitHub", url: direct_url }, Source { name: "gh-proxy.org", url: page_url }];
    let reported = std::sync::Mutex::new(Vec::new());

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (staged, name) = runtime
        .block_on(race(sources, true, |_: &StageError| false, |source, lane| {
            let (signature, pubkey, dir, kept, reported) = (&signature, &pubkey, &dir, &kept, &reported);
            async move {
                let on_chunk = |_, _| reported.lock().unwrap().push(source.name);
                super::download_to_disk(request(&source.url, signature, pubkey, "1.2.3", MAX_PACKAGE_BYTES, dir), &lane, kept, on_chunk, || {}).await
            }
        }))
        .unwrap();

    assert_eq!(name, "GitHub");
    assert_eq!(staged.package.read_verified().unwrap(), payload);
    assert_eq!((direct_asked.load(Ordering::SeqCst), page_asked.load(Ordering::SeqCst)), (1, 1));
    assert!(reported.lock().unwrap().iter().all(|name| *name == "GitHub"), "the error page reported progress");
    drop(staged);
    let _ = fs::remove_dir_all(&dir);
}

fn serve_ranges(payload: Vec<u8>, ranges: bool) -> (String, Arc<std::sync::Mutex<Vec<Option<String>>>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/update.tar.gz", server.server_addr());
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    thread::spawn(move || {
        while let Ok(Some(request)) = server.recv_timeout(Duration::from_secs(10)) {
            let range = request.headers().iter().find(|header| header.field.equiv("Range")).map(|header| header.value.to_string());
            seen.lock().unwrap().push(range.clone());
            let from = range.and_then(|range| range.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok()).filter(|_| ranges);
            let _ = match from {
                Some(from) if from >= payload.len() => request.respond(tiny_http::Response::from_data(Vec::new()).with_status_code(416)),
                Some(from) => {
                    let range = format!("bytes {from}-{}/{}", payload.len() - 1, payload.len());
                    let header = tiny_http::Header::from_bytes("Content-Range", range).unwrap();
                    request.respond(tiny_http::Response::from_data(&payload[from..]).with_chunked_threshold(usize::MAX).with_status_code(206).with_header(header))
                }
                None => request.respond(tiny_http::Response::from_data(payload.clone()).with_chunked_threshold(usize::MAX)),
            };
        }
    });
    (url, asked)
}

fn serve_start_then_hang(start: Vec<u8>, total: usize) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/update.tar.gz", listener.local_addr().unwrap());
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0u8; 4096]);
        let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n").as_bytes());
        let _ = stream.write_all(&start);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = stream.read(&mut [0u8; 16]);
    });
    url
}

#[test]
fn the_next_source_carries_on_from_what_a_dropped_one_left() {
    const HAD: usize = 300 * 1024;
    let payload = make_payload(512 * 1024);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    for prehashed in [true, false] {
        let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", prehashed);
        for (ranges, spoiled, tail) in [(true, false, 0), (false, false, 0), (true, true, 0), (false, true, 0), (true, true, 300 * 1024), (true, false, 180 * 1024)] {
            let label = format!("prehashed={prehashed} ranges={ranges} spoiled={spoiled} tail={tail}");
            let dir = temp_staged_dir("carried-on");
            let kept = KeptPart::default();
            let had = HAD + tail;
            let mut start = payload.iter().copied().cycle().take(had).collect::<Vec<u8>>();
            if spoiled {
                start[10] ^= 0xff;
            }
            let first = serve_start_then_hang(start, 700 * 1024);
            let download = |url: String| {
                let (signature, pubkey, dir, kept) = (&signature, &pubkey, &dir, &kept);
                async move {
                    let mut sizes = Vec::new();
                    let done = super::download_to_disk(request(&url, signature, pubkey, "1.2.3", MAX_PACKAGE_BYTES, dir), &Lane::solo(), kept, |size, total| sizes.push((size, total)), || {}).await;
                    (done, sizes)
                }
            };
            runtime.block_on(async {
                let received = std::cell::Cell::new(0);
                let count = |size, _| received.set(received.get() + size);
                let lane = Lane::solo();
                let mut cut_off = std::pin::pin!(super::download_to_disk(request(&first, &signature, &pubkey, "1.2.3", MAX_PACKAGE_BYTES, &dir), &lane, &kept, count, || {}));
                let all_of_it = std::future::poll_fn(|context| match cut_off.as_mut().poll(context) {
                    Poll::Ready(done) => panic!("{label}: {done:?}"),
                    Poll::Pending if received.get() == had => Poll::Ready(()),
                    Poll::Pending => Poll::Pending,
                });
                tokio::time::timeout(Duration::from_secs(15), all_of_it).await.expect(&label);
            });
            assert_eq!(kept.len(), had as u64, "{label}");

            let (url, asked) = serve_ranges(payload.clone(), ranges);
            let (mut done, sizes) = runtime.block_on(download(url.clone()));
            assert_eq!(sizes[0], (had, Some(payload.len() as u64)), "{label}");
            assert_eq!(asked.lock().unwrap()[0], Some(format!("bytes={had}-")), "{label}");
            if spoiled {
                assert!(matches!(done, Err(StageError::Stale)), "{label}: {done:?}");
                assert!(part_file_sizes(&dir).is_empty(), "{label}");
                done = runtime.block_on(download(url)).0;
                assert_eq!(asked.lock().unwrap().last(), Some(&None), "{label}");
            }
            let staged = done.unwrap();
            assert_eq!(staged.package.read_verified().unwrap(), payload, "{label}");
            assert_eq!(part_file_sizes(&dir), vec![payload.len() as u64], "{label}");
            drop(staged);
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

#[test]
fn a_whole_package_is_not_written_behind_a_part_left_while_it_was_asked_for() {
    use std::io::{Read, Write};

    const LEFT: usize = 200 * 1024;
    let payload = make_payload(512 * 1024);
    let (pubkey, signature) = make_keypair_and_signature(&payload, "timestamp:1700000000\tversion:1.2.3", true);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let late_url = format!("http://{}/update.tar.gz", listener.local_addr().unwrap());
    let dir = temp_staged_dir("left-behind");
    let kept = KeptPart::default();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let staged = thread::scope(|scope| {
        scope.spawn(|| {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            let (_, mut file) = kept.open(&dir, "1.2.3").unwrap();
            file.write_all(&payload[..LEFT]).unwrap();
            drop(file);
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", payload.len()).as_bytes());
            let _ = stream.write_all(&payload);
        });
        let lane = Lane::solo();
        runtime.block_on(super::download_to_disk(request(&late_url, &signature, &pubkey, "1.2.3", MAX_PACKAGE_BYTES, &dir), &lane, &kept, |_, _| {}, || {}))
    })
    .unwrap();
    assert_eq!(staged.package.read_verified().unwrap(), payload);
    assert_eq!(part_file_sizes(&dir), vec![payload.len() as u64]);
    drop(staged);
    let _ = fs::remove_dir_all(&dir);
}
