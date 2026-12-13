use std::collections::BTreeMap;

use serde_json::json;

use super::background::{
    has_active_target, load_state, register_test_message_for_shell, reminder_buttons, save_state,
    PersistedState,
};
use super::engine::COPY_OTP_ACTION;
use crate::kernel::{outlet, settings::Settings, shell, Locale};

#[test]
fn load_state_migrates_only_mail_and_im_health_dismissed_and_prefers_saved_file() {
    let dir = std::env::temp_dir().join(format!("fuyu-msg-bg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let raw_settings = json!({
        "app": "fuyu",
        "version": 1,
        "keys": {
            "fuyu-integration-health-dismissed": r#"{"calendar:c1":"sig0","mail:user@example.invalid":"sig1","im:telegram":"sig2"}"#
        }
    })
    .to_string();
    let settings = Settings::parse(&raw_settings);
    let migrated = load_state(&dir, &settings);
    assert_eq!(
        migrated.health_dismissed.get("mail:user@example.invalid").map(String::as_str),
        Some("sig1")
    );
    assert_eq!(
        migrated.health_dismissed.get("im:telegram").map(String::as_str),
        Some("sig2")
    );
    assert!(!migrated.health_dismissed.contains_key("calendar:c1"));

    let updated = PersistedState {
        health_dismissed: BTreeMap::from([("im:feishu".into(), "sig3".into())]),
    };
    save_state(&dir, &updated).unwrap();
    assert_eq!(load_state(&dir, &settings), updated);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shell_toast_actions_handle_snooze_complete_dismiss_and_copy_otp_through_outlet() {
    let snooze_msg =
        register_test_message_for_shell("shell-snooze@example.invalid", Some("641928"), 10_000)
            .expect("message reminder");
    let snooze_id = snooze_msg.id.clone();
    let buttons = reminder_buttons(&snooze_id, Locale::Chinese).expect("otp buttons");
    assert_eq!(buttons[0].id, COPY_OTP_ACTION);
    outlet::push(snooze_msg);
    shell::toast_clicked(&snooze_id, Some("snooze"));
    assert!(
        has_active_target(&snooze_id),
        "snoozing via shell::toast_clicked keeps the target for the later toast"
    );

    let otp_msg =
        register_test_message_for_shell("shell-otp@example.invalid", Some("314628"), 20_000)
            .expect("otp reminder");
    let otp_id = otp_msg.id.clone();
    outlet::push(otp_msg);
    shell::toast_clicked(&otp_id, Some(COPY_OTP_ACTION));
    assert!(!has_active_target(&otp_id));

    let open_msg =
        register_test_message_for_shell("shell-open@example.invalid", None, 30_000)
            .expect("open reminder");
    let open_id = open_msg.id.clone();
    outlet::push(open_msg);
    shell::toast_clicked(&open_id, None);
    assert!(!has_active_target(&open_id));

    let skip_msg =
        register_test_message_for_shell("shell-skip@example.invalid", None, 40_000)
            .expect("skip reminder");
    let skip_id = skip_msg.id.clone();
    outlet::push(skip_msg);
    shell::toast_clicked(&skip_id, Some("dismiss"));
    assert!(!has_active_target(&skip_id));
}
