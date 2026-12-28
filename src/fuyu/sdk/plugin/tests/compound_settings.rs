use std::collections::BTreeMap;

use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::text;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, SettingKey, Surface, generate_settings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod generated {
    pub const PRESETS: ::fuyu_plugin::SettingKey<Vec<::std::collections::BTreeMap<String, ::fuyu_plugin::api::Json>>> = ::fuyu_plugin::SettingKey::records("presets", Some("[{\"id\":\"row-0\",\"label\":\"默认\",\"weight\":1.0}]"), "id", "", &[("id", ::fuyu_plugin::api::SettingKind::Text, None, None), ("label", ::fuyu_plugin::api::SettingKind::Text, None, None), ("enabled", ::fuyu_plugin::api::SettingKind::Toggle, Some("true"), None), ("weight", ::fuyu_plugin::api::SettingKind::Number, None, None), ("mode", ::fuyu_plugin::api::SettingKind::Choice, Some("\"fast\""), Some("[\"fast\",{\"en\":\"Slow\",\"value\":\"slow\",\"zh\":\"慢\"}]"))]);
    pub const REQUIRED_RULES: ::fuyu_plugin::SettingKey<Vec<::std::collections::BTreeMap<String, ::fuyu_plugin::api::Json>>> = ::fuyu_plugin::SettingKey::records("requiredRules", None, "id", "code", &[("id", ::fuyu_plugin::api::SettingKind::Text, None, None), ("code", ::fuyu_plugin::api::SettingKind::Text, None, None), ("days", ::fuyu_plugin::api::SettingKind::Weekday, Some("[1,5]"), None)]);
    pub const INPUT_FILES: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::paths("inputFiles", Some("[]"));
    pub const WATCH_FOLDERS: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::paths("watchFolders", None);
    pub const SINGLE_FILE: ::fuyu_plugin::SettingKey<String> = ::fuyu_plugin::SettingKey::new("singleFile", Some("\"\""));
    pub const SINGLE_FOLDER: ::fuyu_plugin::SettingKey<String> = ::fuyu_plugin::SettingKey::new("singleFolder", None);
    pub const PLAIN_TAGS: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::new("plainTags", Some("[\"alpha\"]"));
    pub const RETRY_COUNT: ::fuyu_plugin::SettingKey<i64> = ::fuyu_plugin::SettingKey::new("retryCount", Some("3"));
}

const MANIFEST_TOML: &str = r#"
[package]
name = "compound-demo"
version = "0.1.0"

[package.metadata.fuyu]
id = "@demo/compound"
title = { zh = "复合设置", en = "Compound" }
summary = { zh = "测试", en = "Test" }
icon = "assets/icon.svg"
categories = ["tools"]

[[package.metadata.fuyu.settings]]
key = "presets"
kind = "list"
id_key = "id"
default = [{ id = "row-0", label = "默认", weight = 1.0 }]
title = { zh = "预设", en = "Presets" }
item_fields = [
  { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
  { key = "label", kind = "text", title = { zh = "标签", en = "Label" } },
  { key = "enabled", kind = "toggle", default = true, title = { zh = "启用", en = "Enabled" } },
  { key = "weight", kind = "number", title = { zh = "权重", en = "Weight" } },
  { key = "mode", kind = "choice", default = "fast", options = ["fast", { value = "slow", zh = "慢", en = "Slow" }], title = { zh = "模式", en = "Mode" } },
]

[[package.metadata.fuyu.settings]]
key = "requiredRules"
kind = "list"
id_key = "id"
unique_by = "code"
title = { zh = "规则", en = "Rules" }
item_fields = [
  { key = "id", kind = "text", title = { zh = "编号", en = "ID" } },
  { key = "code", kind = "text", title = { zh = "代号", en = "Code" } },
  { key = "days", kind = "weekday", default = [1, 5], title = { zh = "星期", en = "Days" } },
]

[[package.metadata.fuyu.settings]]
key = "inputFiles"
kind = "file"
multiple = true
default = []
title = { zh = "输入文件", en = "Input files" }

[[package.metadata.fuyu.settings]]
key = "watchFolders"
kind = "folder"
multiple = true
title = { zh = "监听目录", en = "Watch folders" }

[[package.metadata.fuyu.settings]]
key = "singleFile"
kind = "file"
default = ""
title = { zh = "单文件", en = "Single file" }

[[package.metadata.fuyu.settings]]
key = "singleFolder"
kind = "folder"
title = { zh = "单目录", en = "Single folder" }

[[package.metadata.fuyu.settings]]
key = "plainTags"
kind = "list"
default = ["alpha"]
title = { zh = "标签", en = "Tags" }

[[package.metadata.fuyu.settings]]
key = "retryCount"
kind = "choice"
default = 3
title = { zh = "重试", en = "Retries" }
"#;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct HandwrittenPreset {
    id: String,
    label: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
    weight: f64,
}

fn default_enabled() -> bool {
    true
}

#[derive(Default, Serialize, Deserialize)]
struct Inspector;

impl Plugin for Inspector {
    type Act = ();

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let presets = match generated::PRESETS.read(env) {
            Ok(rows) => rows
                .iter()
                .map(|row| {
                    format!(
                        "{}:{}:{}:{}:{}:{}",
                        row["id"].as_str().unwrap_or_default(),
                        row["label"].as_str().unwrap_or_default(),
                        row["enabled"].as_bool().unwrap_or_default(),
                        row["weight"].as_f64().unwrap_or_default(),
                        row["mode"].as_str().unwrap_or_default(),
                        row.get("extraNote").and_then(Value::as_str).unwrap_or("-"),
                    )
                })
                .collect::<Vec<_>>()
                .join("|"),
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let files = match generated::INPUT_FILES.read(env) {
            Ok(list) => list.join("|"),
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let folders = match generated::WATCH_FOLDERS.read(env) {
            Ok(list) => list.join("|"),
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let single = match generated::SINGLE_FILE.read(env) {
            Ok(path) => path,
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let tags = match generated::PLAIN_TAGS.read(env) {
            Ok(list) => list.join(","),
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let retries = match generated::RETRY_COUNT.read(env) {
            Ok(n) => n.to_string(),
            Err(err) => format!("err:{}:{}", err.code, err.message),
        };
        let manual = match env.try_setting::<Vec<HandwrittenPreset>>("presets") {
            Ok(Some(rows)) => rows
                .iter()
                .filter(|row| !row.id.is_empty() || !row.label.is_empty() || row.enabled || row.weight.is_finite())
                .count()
                .to_string(),
            Ok(None) => "none".to_owned(),
            Err(err) => err.code,
        };
        text(format!("{presets} / {files} / {folders} / {single} / {tags} / {retries} / {manual}")).into()
    }

    fn act(&mut self, _: (), _: &mut Cx<()>) {}
}

#[test]
fn generate_settings_emits_public_types_for_records_and_multi_paths() {
    let source = generate_settings(MANIFEST_TOML).unwrap();
    assert!(source.contains("pub const PRESETS: ::fuyu_plugin::SettingKey<Vec<::std::collections::BTreeMap<String, ::fuyu_plugin::api::Json>>> = ::fuyu_plugin::SettingKey::records(\"presets\""));
    assert!(source.contains("pub const REQUIRED_RULES: ::fuyu_plugin::SettingKey<Vec<::std::collections::BTreeMap<String, ::fuyu_plugin::api::Json>>> = ::fuyu_plugin::SettingKey::records(\"requiredRules\", None, \"id\", \"code\""));
    assert!(source.contains("pub const INPUT_FILES: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::paths(\"inputFiles\", Some(\"[]\"));"));
    assert!(source.contains("pub const WATCH_FOLDERS: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::paths(\"watchFolders\", None);"));
    assert!(source.contains("pub const SINGLE_FILE: ::fuyu_plugin::SettingKey<String> = ::fuyu_plugin::SettingKey::new(\"singleFile\", Some(\"\\\"\\\"\"));"));
    assert!(source.contains("pub const SINGLE_FOLDER: ::fuyu_plugin::SettingKey<String> = ::fuyu_plugin::SettingKey::new(\"singleFolder\", None);"));
    assert!(source.contains("pub const PLAIN_TAGS: ::fuyu_plugin::SettingKey<Vec<String>> = ::fuyu_plugin::SettingKey::new(\"plainTags\", Some(\"[\\\"alpha\\\"]\"));"));
    assert!(source.contains("pub const RETRY_COUNT: ::fuyu_plugin::SettingKey<i64> = ::fuyu_plugin::SettingKey::new(\"retryCount\", Some(\"3\"));"));
}

#[test]
fn missing_keys_respect_defaults_and_report_not_found_when_absent() {
    let mut host = Fake::<Inspector>::new().start();
    let page = Surface::page("main");
    assert_eq!(
        host.texts(&page),
        ["row-0:默认:true:1:fast:- /  / err:not-found:watchFolders /  / alpha / 3 / none"]
    );
    host.change_settings(BTreeMap::from([
        ("presets".into(), json!([])),
        ("watchFolders".into(), json!([])),
        ("plainTags".into(), json!([])),
        ("retryCount".into(), json!(" 0 ")),
        ("singleFile".into(), json!(42)),
    ]));
    assert_eq!(
        host.texts(&page),
        [" /  /  / 42 /  / 0 / 0"]
    );
}

#[test]
fn form_records_preserve_order_duplicate_labels_optional_defaults_and_extra_columns() {
    let rows = json!([
        {
            "id": "row-2",
            "label": "同名标签",
            "weight": 2.5,
            "extraNote": "kept-from-v2"
        },
        {
            "id": "row-1",
            "label": "同名标签",
            "enabled": false,
            "weight": 1,
            "mode": "slow"
        }
    ]);
    let mut host = Fake::<Inspector>::new()
        .setting("presets", rows)
        .setting("watchFolders", json!(["C:\\Workspace\\项目 A", "D:/素材库/Assets"]))
        .setting("inputFiles", json!(["/Applications/Visual Studio Code.app", "/Users/甲/文稿/Report 2026.pdf"]))
        .setting("singleFile", json!("C:\\Users\\甲\\笔记.md"))
        .start();
    let page = Surface::page("main");
    assert_eq!(
        host.texts(&page),
        ["row-2:同名标签:true:2.5:fast:kept-from-v2|row-1:同名标签:false:1:slow:- / /Applications/Visual Studio Code.app|/Users/甲/文稿/Report 2026.pdf / C:\\Workspace\\项目 A|D:/素材库/Assets / C:\\Users\\甲\\笔记.md / alpha / 3 / 2"]
    );
}

#[test]
fn windows_drives_and_macos_app_bundles_round_trip_without_mixing_single_and_multi_paths() {
    let mut host = Fake::<Inspector>::new()
        .system("windows")
        .setting("inputFiles", json!(["C:\\Program Files\\浮屿\\fuyu.exe", "E:/数据/样本 Sample.json"]))
        .setting("watchFolders", json!(["C:\\Users\\甲\\桌面", "//nas/共享/归档 Archive"]))
        .setting("singleFile", json!("D:\\配置\\settings.toml"))
        .start();
    let page = Surface::page("main");
    assert_eq!(
        host.texts(&page),
        ["row-0:默认:true:1:fast:- / C:\\Program Files\\浮屿\\fuyu.exe|E:/数据/样本 Sample.json / C:\\Users\\甲\\桌面|//nas/共享/归档 Archive / D:\\配置\\settings.toml / alpha / 3 / none"]
    );

    host.change_settings(BTreeMap::from([
        ("inputFiles".into(), json!(["/Applications/Safari.app", "/Users/甲/Downloads/清单 List.csv"])),
        ("watchFolders".into(), json!(["/Users/甲/Projects/浮屿", "/Volumes/Backup/资料 Archive"])),
        ("singleFile".into(), json!("/Applications/Notes.app")),
    ]));
    assert_eq!(
        host.texts(&page),
        ["row-0:默认:true:1:fast:- / /Applications/Safari.app|/Users/甲/Downloads/清单 List.csv / /Users/甲/Projects/浮屿|/Volumes/Backup/资料 Archive / /Applications/Notes.app / alpha / 3 / none"]
    );

    host.change_settings(BTreeMap::from([
        ("inputFiles".into(), json!("C:\\only-one.txt")),
        ("watchFolders".into(), json!(["C:\\ok", ""])),
        ("singleFile".into(), json!(["C:\\unexpected-list.txt"])),
    ]));
    let rendered = &host.texts(&page)[0];
    assert!(rendered.contains("err:bad-params:invalid setting inputFiles"));
    assert!(rendered.contains("err:bad-params:invalid setting watchFolders"));
    assert!(rendered.contains("err:bad-params:invalid setting singleFile"));
}

#[test]
fn invalid_records_never_drop_rows_or_fall_back_to_defaults() {
    let mut host = Fake::<Inspector>::new().start();
    let page = Surface::page("main");
    let invalid_cases = [
        json!("not-an-array"),
        json!(["row-1"]),
        json!([null]),
        json!([{"label": "缺行号", "weight": 1.0}]),
        json!([{"id": "   ", "label": "空行号", "weight": 1.0}]),
        json!([
            {"id": "dup-1", "label": "甲", "weight": 1.0},
            {"id": "dup-1", "label": "乙", "weight": 2.0}
        ]),
        json!([{"id": "row-1", "label": "缺必填数值列"}]),
        json!([{"id": "row-1", "label": "布尔写成字", "enabled": "true", "weight": 1.0}]),
        json!([{"id": "row-1", "label": "数值写成字", "weight": "1.0"}]),
        json!([{"id": "row-1", "label": "显式空值", "enabled": null, "weight": 1.0}]),
        json!([{"id": "row-1", "label": "非法选项", "weight": 1.0, "mode": "turbo"}]),
    ];
    for bad in invalid_cases {
        host.change_settings(BTreeMap::from([("presets".into(), bad)]));
        let rendered = &host.texts(&page)[0];
        assert!(rendered.starts_with("err:bad-params:invalid setting presets /"), "{rendered}");
    }
}

#[test]
fn unique_by_and_manual_setting_keys_remain_compatible() {
    #[derive(Default, Serialize, Deserialize)]
    struct UniquePlugin;

    impl Plugin for UniquePlugin {
        type Act = ();

        fn view(&self, _: &Surface, env: &Env) -> Node {
            let legacy = SettingKey::<i64>::new("legacyCount", Some("15")).read(env).unwrap();
            let folder = match generated::SINGLE_FOLDER.read(env) {
                Ok(v) => v,
                Err(e) => e.code,
            };
            let rules = match generated::REQUIRED_RULES.read(env) {
                Ok(rows) => rows
                    .iter()
                    .map(|r| format!("{}:{}:{:?}", r["id"].as_str().unwrap(), r["code"].as_str().unwrap(), r["days"]))
                    .collect::<Vec<_>>()
                    .join("|"),
                Err(e) => format!("{}:{}", e.code, e.message),
            };
            text(format!("{legacy}|{folder}|{rules}")).into()
        }

        fn act(&mut self, _: (), _: &mut Cx<()>) {}
    }

    let mut host = Fake::<UniquePlugin>::new().start();
    let page = Surface::page("main");
    assert_eq!(host.texts(&page), ["15|not-found|not-found:requiredRules"]);

    host.change_settings(BTreeMap::from([
        ("legacyCount".into(), json!(" 9 ")),
        ("singleFolder".into(), json!("/Users/甲/工程")),
        ("requiredRules".into(), json!([
            {"id": "r-1", "code": "A"},
            {"id": "r-2", "code": "B", "days": [2, 4]}
        ])),
    ]));
    assert_eq!(host.texts(&page), ["9|/Users/甲/工程|r-1:A:Array [Number(1), Number(5)]|r-2:B:Array [Number(2), Number(4)]"]);

    host.change_settings(BTreeMap::from([
        ("requiredRules".into(), json!([
            {"id": "r-1", "code": "SAME"},
            {"id": "r-2", "code": "SAME"}
        ])),
    ]));
    let out = &host.texts(&page)[0];
    assert!(out.contains("bad-params:invalid setting requiredRules"), "{out}");
}

#[test]
fn generate_settings_reports_the_offending_key_for_invalid_declarations() {
    let bad_manifests = [
        (
            "badMultiText",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "badMultiText", kind = "text", multiple = true, title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "badSaveMulti",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "badSaveMulti", kind = "file", multiple = true, mode = "save", title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "badMultiDefault",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "badMultiDefault", kind = "file", multiple = true, default = "", title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "emptyColumns",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "emptyColumns", kind = "list", id_key = "id", item_fields = [], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "missingIdKey",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "missingIdKey", kind = "list", item_fields = [{ key = "id", kind = "text", title = { zh = "甲", en = "A" } }], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "nonTextIdKey",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "nonTextIdKey", kind = "list", id_key = "id", item_fields = [{ key = "id", kind = "number", title = { zh = "甲", en = "A" } }], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "nestedFileCol",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "nestedFileCol", kind = "list", id_key = "id", item_fields = [
              { key = "id", kind = "text", title = { zh = "甲", en = "A" } },
              { key = "path", kind = "file", title = { zh = "乙", en = "B" } }
            ], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "dupDefaultRows",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "dupDefaultRows", kind = "list", id_key = "id", default = [{ id = "same" }, { id = "same" }], item_fields = [
              { key = "id", kind = "text", title = { zh = "甲", en = "A" } }
            ], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::BAD_PARAMS,
        ),
        (
            "futureColKind",
            r#"
            [package.metadata.fuyu]
            settings = [{ key = "futureColKind", kind = "list", id_key = "id", item_fields = [
              { key = "id", kind = "text", title = { zh = "甲", en = "A" } },
              { key = "next", kind = "quantum", title = { zh = "乙", en = "B" } }
            ], title = { zh = "甲", en = "A" } }]
            "#,
            Failure::UNSUPPORTED,
        ),
    ];
    for (expected_key, toml_src, expected_code) in bad_manifests {
        let err = generate_settings(toml_src).unwrap_err();
        assert_eq!(err.code, expected_code, "{expected_key}: {err:?}");
        assert!(err.message.contains(expected_key), "{expected_key}: {}", err.message);
    }
}
