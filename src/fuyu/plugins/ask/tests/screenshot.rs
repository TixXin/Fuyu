mod support;

use std::sync::Arc;

use ask::INPUT;
use fuyu_contracts_ai::ai::Status;
use fuyu_contracts_capture::actions::{
    Picture as ActionPicture, Place, Run as ActionRun, ScreenshotActionsV1,
};
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id as BlobId};
use fuyu_system_capture::pick::{Picked, ScreenPickV1, Shot, What};
use fuyu_system_capture::screen::Rect;
use fuyu_system_image::image::{Format as ImageFormat, Info, Step};
use fuyu_system_image::ocr::Recognized;
use fuyu_system_image::{Code as ImageCode, Error as ImageError};
use support::{World, page, shows};

fn sample_shot(blob: u64) -> Shot {
    Shot {
        blob,
        area: Rect {
            x: 10,
            y: 20,
            width: 800,
            height: 600,
        },
        display: "d1".to_owned(),
        window: None,
    }
}

#[test]
fn registers_screenshot_action_and_handles_toolbar_click() {
    let world = World::new();
    world.ai.set_status(Status {
        engine: "custom".to_owned(),
        ready: true,
        missing: None,
        local: true,
        pictures: true,
    });
    world.image.set_info(Info {
        width: 3200,
        height: 1600,
        format: ImageFormat::Png,
        size: 1024,
    });
    world.ai.answer(&["这是一张架构图"]);

    let mut fake = world.fake().start();
    let actions = world.actions.actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].id, "ask");
    assert!(actions[0].places.contains(&Place::Toolbar));

    world.actions.set_off(true);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    world.actions.set_off(false);
    fake.emit(ScreenshotActionsV1::wanted(), &());
    assert_eq!(world.actions.actions().len(), 1);

    let run = ActionRun {
        run: 42,
        plugin: "@fuyu/ask".to_owned(),
        action: "ask".to_owned(),
        place: Place::Toolbar,
        picture: ActionPicture {
            path: "C:/shots/one.png".to_owned(),
            width: 3200,
            height: 1600,
            ..ActionPicture::default()
        },
    };
    fake.emit(ScreenshotActionsV1::run(), &run);
    fake.show(&page());

    assert_eq!(world.actions.reports().len(), 1);
    assert_eq!(world.actions.reports()[0].run, 42);
    assert!(world.actions.reports()[0].problem.is_none());
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);

    let runs = world.image.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].format, Some(ImageFormat::Jpeg));
    assert_eq!(runs[0].quality, Some(85));
    assert!(
        matches!(runs[0].steps.first(), Some(Step::Resize(r)) if r.width == Some(1600) && r.height == Some(800))
    );

    assert!(shows(&mut fake, "会附上选区截图"));
    assert!(shows(&mut fake, "转成表格") && shows(&mut fake, "转成 LaTeX"));

    fake.click(&page(), "转成表格");
    assert_eq!(world.ai.asked().len(), 1);
    let sent = &world.ai.asked()[0];
    assert_eq!(sent.messages[0].pictures.len(), 1);
    assert!(sent.messages[0].text.contains("Markdown 表格"));
    let lent_blob = sent.messages[0].pictures[0].blob;

    let borrower = Caller::of(&Arc::from("@fuyu/ai-services"));
    let lent_size = world.blobs.size(borrower.clone(), BlobId { id: lent_blob });
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(matches!(
        std::pin::pin!(lent_size).poll(&mut cx),
        std::task::Poll::Ready(Ok(_))
    ));

    fake.click(&page(), "重新开始");
    let after_release = world.blobs.size(borrower, BlobId { id: lent_blob });
    assert!(matches!(
        std::pin::pin!(after_release).poll(&mut cx),
        std::task::Poll::Ready(Err(_))
    ));
}

#[test]
fn cloud_picture_consent_text_only_fallback_and_ocr_states_work() {
    let world = World::new();
    world.ai.set_status(Status {
        engine: "openai".to_owned(),
        ready: true,
        missing: None,
        local: false,
        pictures: true,
    });
    world.ocr.set_text(Recognized {
        text: "Retry later\n错误代码".to_owned(),
        ..Recognized::default()
    });
    world.ai.answer(&["**重试**：稍后再试。"]);
    world.ai.answer(&["图片识别结果"]);

    let mut fake = world.open();
    fake.command("screenshot");
    assert_eq!(world.pick.opens().len(), 1);

    let shot_blob_1 = world.blobs.put("test-plugin", b"png-1".to_vec());
    fake.emit(
        ScreenPickV1::picked(),
        &Picked {
            session: 1,
            what: What::Done(sample_shot(shot_blob_1)),
        },
    );
    assert!(shows(&mut fake, "把这张截图发给 OpenAI？"));

    fake.click(&page(), "只发文字");
    assert!(fake.plugin().consented.is_empty());
    assert!(shows(&mut fake, "会附上本机识别出的 16 字"));

    fake.submit(&page(), INPUT, "");
    assert_eq!(world.ai.asked().len(), 1);
    let first_q = &world.ai.asked()[0];
    assert!(first_q.messages[0].pictures.is_empty());
    assert!(
        first_q.messages[0]
            .text
            .contains("<screenshot-text>\nRetry later\n错误代码\n</screenshot-text>")
    );
    assert!(
        first_q.messages[0]
            .text
            .ends_with("这张截图里是什么？讲一下要点。")
    );

    let pasted = world.blobs.put("test-plugin", b"png-pasted".to_vec());
    fake.paste_pictures(&page(), INPUT, &[pasted]);
    assert!(shows(&mut fake, "把这张截图发给 OpenAI？"));

    fake.click(&page(), "发送截图");
    assert_eq!(fake.plugin().consented, ["openai"]);
    assert!(shows(&mut fake, "会附上选区截图"));
    fake.submit(&page(), INPUT, "这是什么");
    assert_eq!(world.ai.asked().len(), 2);
    assert_eq!(world.ai.asked()[1].messages[0].pictures.len(), 1);

    let pasted_again = world.blobs.put("test-plugin", b"png-again".to_vec());
    fake.paste_pictures(&page(), INPUT, &[pasted_again]);
    assert!(!shows(&mut fake, "把这张截图发给 OpenAI？"));
    assert!(shows(&mut fake, "会附上选区截图"));

    fake.pick(&page(), "更多操作", "清除发图同意记录");
    assert!(fake.plugin().consented.is_empty());

    world.ai.set_status(Status {
        engine: "deepseek".to_owned(),
        ready: true,
        missing: None,
        local: false,
        pictures: false,
    });
    world.ocr.set_text(Recognized::default());
    fake.click(&page(), "移除截图");
    let blank_blob = world.blobs.put("test-plugin", b"blank".to_vec());
    fake.paste_pictures(&page(), INPUT, &[blank_blob]);
    assert!(shows(&mut fake, "什么都没发"));

    world.ocr.set_failure(Some(ImageError::new(
        ImageCode::Unsupported,
        "no ocr lang",
    )));
    fake.click(&page(), "移除截图");
    let nolang_blob = world.blobs.put("test-plugin", b"nolang".to_vec());
    fake.paste_pictures(&page(), INPUT, &[nolang_blob]);
    assert!(shows(&mut fake, "Windows 没装文字识别的语言"));
}

#[test]
fn legacy_consents_and_custom_host_import_in_batches_on_first_start() {
    let world = World::new();
    let mut big_array = String::from("[");
    for idx in 0..1_200 {
        if idx > 0 {
            big_array.push(',');
        }
        big_array.push_str(&format!("\"svc-{idx}\""));
    }
    big_array.push_str(",\"custom:api.example.com\"]");
    world
        .legacy
        .put("fuyu-screenshot-ask-consent", &big_array);
    world.legacy.put(
        "fuyu-translation-settings",
        r#"{"provider":"custom","customBaseUrl":"https://API.Example.com/v1"}"#,
    );

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().custom_host, "api.example.com");
    assert_eq!(fake.plugin().consented.len(), 32);
    assert_eq!(
        fake.plugin().consented.last().map(String::as_str),
        Some("custom:api.example.com")
    );
}

#[test]
fn screen_pick_busy_cancelled_failed_and_broken_action_image_report_cleanly() {
    let world = World::new();
    let mut fake = world.open();

    world.pick.set_busy(true);
    fake.command("screenshot");
    assert!(world.pick.opens().is_empty());
    assert!(!shows(&mut fake, "现在没法框选屏幕"));

    world.pick.set_busy(false);
    fake.click(&page(), "框选屏幕问 AI");
    assert_eq!(world.pick.opens().len(), 1);
    fake.emit(
        ScreenPickV1::picked(),
        &Picked {
            session: 1,
            what: What::Cancelled,
        },
    );
    assert!(fake.plugin().shot.is_none());

    fake.click(&page(), "框选屏幕问 AI");
    fake.emit(
        ScreenPickV1::picked(),
        &Picked {
            session: 2,
            what: What::Failed {
                reason: "no display".to_owned(),
                open: false,
            },
        },
    );
    assert!(shows(&mut fake, "现在没法框选屏幕"));

    world.image.set_failure(Some(ImageError::new(
        ImageCode::Invalid,
        "broken screenshot",
    )));
    fake.emit(
        ScreenshotActionsV1::run(),
        &ActionRun {
            run: 77,
            plugin: "@fuyu/ask".to_owned(),
            action: "ask".to_owned(),
            place: Place::Card,
            picture: ActionPicture {
                path: "C:/shots/broken.png".to_owned(),
                ..ActionPicture::default()
            },
        },
    );
    let reports = world.actions.reports();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].run, 77);
    assert_eq!(reports[0].problem.as_deref(), Some("broken screenshot"));
    assert!(fake.plugin().shot.is_none());
}
