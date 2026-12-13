use fuyu_kernel::messages::{
    background::{has_active_target, register_test_message_for_shell, reminder_buttons},
    engine::COPY_OTP_ACTION,
};

use crate::kernel::{outlet, shell, Locale};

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
