use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine,
};
use flate2::{write::GzEncoder, Compression};

use super::{
    decode_action_data, find_in_args, is_action_file_name, is_export_content, is_export_name, parse_action_link, request_of,
    split_opened_urls, store_pending, take_pending, ActionOpen, ActionRequest, MAX_ACTION_BYTES, MAX_IMPORT_LINK_LENGTH,
};
use crate::plugin_kernel::market_link::parse_market_install_link;

const DOC: &str = r#"{"format":1,"id":"local/k3m9x2qa","title":"搜一下","steps":[{"type":"openUrl","url":"https://github.com/search?q={{input|url}}"}]}"#;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn import_link(text: &str) -> String {
    format!("fuyu://action/import?d={}", URL_SAFE_NO_PAD.encode(gzip(text.as_bytes())))
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("fuyu-action-link-{prefix}-{}-{stamp}-{seq}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn parses_install_links_like_market_links() {
    let install = |id: &str| Some(ActionOpen::Install(id.into()));
    assert_eq!(parse_action_link("fuyu://action/install/@someone/summarize-to-todo"), install("@someone/summarize-to-todo"));
    assert_eq!(parse_action_link("fuyu://action/install/someone/summarize/"), install("@someone/summarize"));
    assert_eq!(parse_action_link("FUYU://Action/Install/@alice/a_1.0?from=site#top"), install("@alice/a_1.0"));
    let long = format!("fuyu://action/install/@fuyu/{}", "a".repeat(490));
    assert_eq!(parse_action_link(&long), None);
    for raw in [
        "fuyu://action/install/weather",
        "fuyu://action/install/@fuyu/",
        "fuyu://action/install/@/weather",
        "fuyu://action/install/@@fuyu/weather",
        "fuyu://action/install/@fuyu/weather/extra",
        "fuyu://action/install/@Fuyu/weather",
        "fuyu://action/install/@fuyu/a..b",
        "fuyu://action/install/@../weather",
        "fuyu://action/install/@fuyu/a b",
        "fuyu://action/uninstall/@fuyu/weather",
        "fuyu://actions/install/@fuyu/weather",
        "fuyu://market/install/@fuyu/weather",
        "focusd://action/install/@fuyu/weather",
        "fuyu:action/install/@fuyu/weather",
    ] {
        assert_eq!(parse_action_link(raw), None, "{raw}");
    }
}

#[test]
fn decodes_import_links_with_or_without_padding() {
    assert_eq!(parse_action_link(&import_link(DOC)), Some(ActionOpen::Link(DOC.into())));
    let padded = format!("FUYU://ACTION/IMPORT/?from=chat&d={}#x", URL_SAFE.encode(gzip(DOC.as_bytes())));
    assert_eq!(parse_action_link(&padded), Some(ActionOpen::Link(DOC.into())));
    assert_eq!(find_in_args(["--flag", import_link(DOC).as_str()], None), Some(ActionOpen::Link(DOC.into())));
}

#[test]
fn rejects_bad_import_links() {
    let data = URL_SAFE_NO_PAD.encode(gzip(DOC.as_bytes()));
    let standard = STANDARD.encode(gzip(DOC.as_bytes()));
    let not_gzip = URL_SAFE_NO_PAD.encode(DOC.as_bytes());
    let not_object = URL_SAFE_NO_PAD.encode(gzip(b"[1,2,3]"));
    let not_json = URL_SAFE_NO_PAD.encode(gzip(b"{nope"));
    let not_utf8 = URL_SAFE_NO_PAD.encode(gzip(&[b'{', 0xff, 0xfe, b'}']));
    let truncated = &data[..data.len() / 2];
    for raw in [
        "fuyu://action/import".to_string(),
        "fuyu://action/import?d=".to_string(),
        "fuyu://action/import?x=1".to_string(),
        format!("fuyu://action/import?d={data}&d={data}"),
        format!("fuyu://action/import/more?d={data}"),
        format!("fuyu://action/share?d={data}"),
        format!("fuyu://market/import?d={data}"),
        format!("https://action/import?d={data}"),
        format!("fuyu://action/import?d={standard}"),
        format!("fuyu://action/import?d={not_gzip}"),
        format!("fuyu://action/import?d={not_object}"),
        format!("fuyu://action/import?d={not_json}"),
        format!("fuyu://action/import?d={not_utf8}"),
        format!("fuyu://action/import?d={truncated}"),
        format!("fuyu://action/import?d={data}%20"),
        format!("fuyu://action/import?d= {data}"),
        format!("fuyu://action/import?d={data}\n"),
    ] {
        assert_eq!(parse_action_link(&raw), None, "{raw}");
    }
}

#[test]
fn import_links_stop_at_8_kb_and_64_kb_unpacked() {
    let filler = |len: usize| format!(r#"{{"format":1,"pad":"{}"}}"#, "x".repeat(len));
    let unpacked_limit = filler(MAX_ACTION_BYTES - 21);
    assert_eq!(unpacked_limit.len(), MAX_ACTION_BYTES);
    assert_eq!(parse_action_link(&import_link(&unpacked_limit)), Some(ActionOpen::Link(unpacked_limit.clone())));
    assert_eq!(parse_action_link(&import_link(&filler(MAX_ACTION_BYTES - 20))), None);
    assert_eq!(decode_action_data(&URL_SAFE_NO_PAD.encode(gzip(&vec![b' '; 50 * 1024 * 1024]))), None);

    let mut seed = 0x2545_f491_u32;
    let noise: String = (0..14000)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            char::from(b'a' + (seed % 26) as u8)
        })
        .collect();
    let big = import_link(&format!(r#"{{"pad":"{noise}"}}"#));
    assert!(big.len() > MAX_IMPORT_LINK_LENGTH);
    assert_eq!(parse_action_link(&big), None);
    let market = |pad: usize| format!("fuyu://market/install/@fuyu/weather?x={}", "a".repeat(pad));
    assert_eq!(parse_market_install_link(&market(512 - 38)), Some("@fuyu/weather".into()));
    assert_eq!(parse_market_install_link(&market(513 - 38)), None);
}

#[test]
fn finds_action_files_in_args_and_opened_urls() {
    let temp = TempDir::new("args");
    let file = temp.0.join("用 GitHub 搜.fuyuaction");
    let legacy = temp.0.join("用 GitHub 搜.fuyu-action.json");
    let copy = temp.0.join("search.Fuyu-Action (2).JSON");
    let plain = temp.0.join("package.json");
    let folder = temp.0.join("folder.fuyuaction");
    fs::write(&file, DOC).unwrap();
    fs::write(&legacy, DOC).unwrap();
    fs::write(&copy, DOC).unwrap();
    fs::write(&plain, "{}").unwrap();
    fs::create_dir_all(&folder).unwrap();

    assert!(is_action_file_name("a.fuyuaction"));
    assert!(is_action_file_name("a (1).FuyuAction"));
    assert!(is_action_file_name("a.fuyu-action.json"));
    assert!(is_action_file_name("a.fuyu-action (1).json"));
    assert!(!is_action_file_name("a.fuyuaction.exe"));
    assert!(!is_action_file_name("a.fuyu-action.json.exe"));
    assert!(!is_action_file_name("a.json"));
    assert!(!is_action_file_name("a.fuyu"));
    assert_eq!(find_in_args(["package.json", "用 GitHub 搜.fuyuaction"], Some(&temp.0)), Some(ActionOpen::File(file.clone())));
    assert_eq!(find_in_args(["用 GitHub 搜.fuyu-action.json"], Some(&temp.0)), Some(ActionOpen::File(legacy.clone())));
    assert_eq!(find_in_args([copy.as_os_str()], None), Some(ActionOpen::File(copy.clone())));
    assert_eq!(find_in_args(["folder.fuyuaction", "missing.fuyuaction", "package.json"], Some(&temp.0)), None);

    let file_url = reqwest::Url::from_file_path(&file).unwrap();
    let plain_url = reqwest::Url::from_file_path(&plain).unwrap();
    let market = reqwest::Url::parse("fuyu://market/install/@fuyu/weather").unwrap();
    let link = reqwest::Url::parse(&import_link(DOC)).unwrap();
    assert_eq!(find_in_args([file_url.as_str()], None), Some(ActionOpen::File(file.clone())));
    let (found, rest) = split_opened_urls(&[plain_url.clone(), file_url.clone(), market.clone()]);
    assert_eq!(found, Some(ActionOpen::File(file.clone())));
    assert_eq!(rest, vec![plain_url, market.clone()]);
    let (found, rest) = split_opened_urls(&[link, file_url]);
    assert_eq!(found, Some(ActionOpen::Link(DOC.into())));
    assert!(rest.is_empty());
    let (found, rest) = split_opened_urls(std::slice::from_ref(&market));
    assert_eq!(found, None);
    assert_eq!(rest, vec![market]);
}

#[test]
fn turns_pending_opens_into_requests() {
    let temp = TempDir::new("read");
    let file = temp.0.join("a.fuyuaction");
    let big = temp.0.join("big.fuyuaction");
    fs::write(&file, format!("\u{feff}{DOC}")).unwrap();
    fs::write(&big, vec![b' '; MAX_ACTION_BYTES + 1]).unwrap();

    store_pending(ActionOpen::Install("@a/b".into()));
    store_pending(ActionOpen::File(file.clone()));
    let request = request_of(take_pending().unwrap()).unwrap();
    assert_eq!(take_pending(), None);
    assert_eq!(request, ActionRequest::File { file_name: "a.fuyuaction".into(), text: DOC.into() });
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({ "kind": "file", "fileName": "a.fuyuaction", "text": DOC })
    );
    assert_eq!(serde_json::to_value(request_of(ActionOpen::Install("@a/b".into())).unwrap()).unwrap(), serde_json::json!({ "kind": "install", "id": "@a/b" }));
    assert_eq!(serde_json::to_value(request_of(ActionOpen::Link("{}".into())).unwrap()).unwrap(), serde_json::json!({ "kind": "link", "text": "{}" }));
    assert_eq!(request_of(ActionOpen::File(big)).unwrap_err().code(), "actionFile.tooLarge");
    assert_eq!(request_of(ActionOpen::File(temp.0.join("gone.fuyuaction"))).unwrap_err().code(), "file.read");
}

#[test]
fn checks_export_names_and_contents() {
    for name in ["用 GitHub 搜.fuyuaction", "summarize-to-todo.fuyuaction", "a.fuyuaction"] {
        assert!(is_export_name(name), "{name}");
    }
    for name in [
        ".fuyuaction",
        "a.json",
        "a.fuyu-action.json",
        "a.fuyuaction.exe",
        "../a.fuyuaction",
        r"..\a.fuyuaction",
        "a/b.fuyuaction",
        "a:b.fuyuaction",
        ".hidden.fuyuaction",
        "a..b.fuyuaction",
        "trailing .fuyuaction",
        "a\nb.fuyuaction",
        &format!("{}.fuyuaction", "长".repeat(110)),
    ] {
        assert!(!is_export_name(name), "{name}");
    }
    assert!(is_export_content(DOC));
    assert!(!is_export_content("[]"));
    assert!(!is_export_content("not json"));
    assert!(!is_export_content(&format!(r#"{{"pad":"{}"}}"#, "x".repeat(MAX_ACTION_BYTES))));
}
