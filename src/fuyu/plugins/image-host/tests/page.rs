mod common;

use common::{
    CARGO, PLUGIN_TEST_CALLER, World, clipboard_text, field, json_state, ok_response, status_text,
    surface, xml_error,
};
use fuyu_plugin::Plugin;
use fuyu_plugin::api::{Frame, Inbound};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Control, check};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use image_host::ImageHost;
use image_host::model::{ACCESS_KEY_ID, CopyFormat, HostConfig, SECRET_ACCESS_KEY};
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn zh_and_en_text_tables_have_matching_keys() {
    assert_texts(ImageHost::TEXT);
}

#[test]
fn page_passes_audit_in_both_languages_and_both_systems_across_states() {
    for locale in ["zh-CN", "en"] {
        for system in ["windows", "macos"] {
            let world = World::default();
            let mut empty_fake = world
                .fake()
                .locale(locale)
                .system(system)
                .state(json!({ "imported": true }))
                .start();
            empty_fake.show(&surface());
            empty_fake.audit(&surface());

            let status = status_text(&mut empty_fake, "status").unwrap();
            if locale == "zh-CN" {
                assert!(status.contains("还差："));
            } else {
                assert!(status.contains("Still needed:"));
            }
            assert!(!field(&mut empty_fake, "test").unwrap().disabled.is_empty());
            assert!(!field(&mut empty_fake, "clearKeys").unwrap().disabled.is_empty());

            empty_fake.fill(&surface(), "endpoint", "http://bad.example.com");
            empty_fake.fill(&surface(), "bucket", "Bad_Bucket");
            empty_fake.fill(&surface(), "publicBase", "ftp://bad");
            assert!(field(&mut empty_fake, "endpointWarn").is_some());
            assert!(field(&mut empty_fake, "bucketWarn").is_some());
            assert!(field(&mut empty_fake, "publicBaseWarn").is_some());
            empty_fake.audit(&surface());

            let ready_world = World::configured();
            ready_world.net.answer(ok_response());
            ready_world.net.answer(xml_error(403, "AccessDenied", "denied"));
            let mut ready_fake = ready_world
                .fake()
                .locale(locale)
                .system(system)
                .state(json_state(World::ready_config()))
                .start();
            ready_fake.show(&surface());
            ready_fake.audit(&surface());
            assert!(field(&mut ready_fake, "test").unwrap().disabled.is_empty());

            ready_fake.fill(&surface(), "test", Value::Null);
            assert!(field(&mut ready_fake, "last").is_some());
            ready_fake.audit(&surface());

            ready_fake.fill(&surface(), "test", Value::Null);
            assert!(field(&mut ready_fake, "error").is_some());
            ready_fake.audit(&surface());
        }
    }
}

#[test]
fn narrow_window_renders_valid_tree() {
    let world = World::configured();
    let mut fake = world.start_ready();
    let frame = Frame { width: 280, height: 360, dark: true };
    fake.send(Inbound::Render { id: 999, surface: surface(), frame });
    let node = fake.render(&surface());
    check(&node).expect("valid view tree");
    fake.audit(&surface());
}

#[test]
fn secrets_never_appear_in_saved_state_or_ui_and_clear_removes_both() {
    let world = World::default();
    let mut fake = world.fake().state(json!({ "imported": true })).start();
    fake.show(&surface());

    fake.fill(&surface(), "accessKeyId", " \u{200b}AKID-SECRET-1\n ");
    fake.fill(&surface(), "secretAccessKey", "\u{feff}VERY-SECRET-2\r\n");

    assert!(matches!(
        field(&mut fake, "accessKeyId").unwrap().control,
        Control::Secret { kept: true, .. }
    ));
    assert!(matches!(
        field(&mut fake, "secretAccessKey").unwrap().control,
        Control::Secret { kept: true, .. }
    ));

    let saved_json = serde_json::to_string(&fake.saved()).unwrap();
    let texts = fake.texts(&surface()).join("\n");
    assert!(!saved_json.contains("AKID-SECRET-1"));
    assert!(!saved_json.contains("VERY-SECRET-2"));
    assert!(!texts.contains("AKID-SECRET-1"));
    assert!(!texts.contains("VERY-SECRET-2"));

    fake.fill(&surface(), "accessKeyId", "  \u{200b}  ");
    assert!(field(&mut fake, "notice").is_some());

    fake.fill(&surface(), "clearKeys", Value::Null);
    assert!(matches!(
        field(&mut fake, "accessKeyId").unwrap().control,
        Control::Secret { kept: false, .. }
    ));
    assert!(matches!(
        field(&mut fake, "secretAccessKey").unwrap().control,
        Control::Secret { kept: false, .. }
    ));
    assert!(!field(&mut fake, "clearKeys").unwrap().disabled.is_empty());
}

#[test]
fn secrets_store_failure_recovers_when_reopening_settings() {
    let world = World::default();
    world.secrets.set_unreadable(true);
    let mut fake = world.fake().state(json!({ "imported": true })).start();
    assert!(status_text(&mut fake, "error").unwrap().contains("凭据"));
    fake.audit(&surface());

    world.secrets.set_unreadable(false);
    world.secrets.put(PLUGIN_TEST_CALLER, ACCESS_KEY_ID, "AKID");
    world.secrets.put(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY, "SECRET");
    fake.show(&surface());

    assert!(field(&mut fake, "error").is_none());
    assert!(fake.plugin().ui.keys.both());
}

#[test]
fn editing_any_setting_clears_previous_error_and_persists_across_restart() {
    let world = World::configured();
    world.net.answer(xml_error(500, "InternalError", "boom"));
    let mut fake = world.start_ready();
    fake.fill(&surface(), "test", Value::Null);
    assert!(field(&mut fake, "error").is_some());

    fake.fill(&surface(), "region", "ap-northeast-1");
    assert!(field(&mut fake, "error").is_none());
    fake.fill(&surface(), "pathStyle", true);
    fake.fill(&surface(), "prefix", "shots/work");
    fake.fill(&surface(), "copyAs", "url");

    let saved = fake.stop();
    let restarted = world.fake().state(saved).start();
    assert_eq!(restarted.plugin().config.region, "ap-northeast-1");
    assert!(restarted.plugin().config.path_style);
    assert_eq!(restarted.plugin().config.prefix, "shots/work/");
    assert_eq!(restarted.plugin().config.copy_as, CopyFormat::Url);
}

#[test]
fn copy_last_button_copies_formatted_link() {
    let world = World::configured();
    world.net.answer(ok_response());
    let mut fake = world.start_ready();

    fake.fill(&surface(), "test", Value::Null);
    fake.fill(&surface(), "copyLast", Value::Null);

    assert_eq!(
        clipboard_text(&world).as_deref(),
        Some("![](https://cdn.example.test/img/fuyu/fuyu-image-host-test.png)")
    );
    assert!(field(&mut fake, "notice").is_some());
    fake.audit(&surface());
}

#[test]
fn busy_state_disables_test_and_upload_and_passes_audit() {
    let secrets = Arc::<FakeSecrets>::default();
    secrets.put(PLUGIN_TEST_CALLER, ACCESS_KEY_ID, "AKID");
    secrets.put(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY, "SECRET");

    let mut fake = Fake::<ImageHost>::new()
        .manifest(CARGO)
        .serve::<SecretsV1>(secrets)
        .serve::<FsV1>(Arc::<FakeFs>::default())
        .serve::<BlobV1>(Arc::<FakeBlob>::default())
        .serve::<ClipboardV1>(Arc::<FakeClipboard>::default())
        .serve::<TimerV1>(Arc::<FakeTimer>::default())
        .serve::<IslandV1>(Arc::<FakeIsland>::default())
        .serve::<LegacyV1>(Arc::<FakeLegacy>::default())
        .state(json_state(HostConfig {
            endpoint: "https://abc.r2.cloudflarestorage.com".to_owned(),
            bucket: "shots".to_owned(),
            ..HostConfig::default()
        }))
        .start();

    fake.fill(&surface(), "test", Value::Null);
    assert!(fake.plugin().ui.busy);
    assert!(!field(&mut fake, "test").unwrap().disabled.is_empty());
    assert!(!field(&mut fake, "uploadFile").unwrap().disabled.is_empty());
    fake.audit(&surface());
}
