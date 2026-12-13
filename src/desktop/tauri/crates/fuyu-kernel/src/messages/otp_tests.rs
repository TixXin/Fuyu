use super::otp::{extract_verification_code, has_verification_clue, html_to_plain_text};

#[test]
fn extracts_chinese_and_english_verification_codes_from_subjects_and_bodies() {
    assert_eq!(
        extract_verification_code(
            "【示例服务】登录验证码 418209，有效时间为 5 分钟，客服电话 4001001111",
            "",
            false,
        )
        .as_deref(),
        Some("418209")
    );
    assert_eq!(
        extract_verification_code(
            "[ExampleHub] Please verify your device",
            "Verification code: 726305\nIf you did not request this in 2026, ignore this email.",
            false,
        )
        .as_deref(),
        Some("726305")
    );
    assert_eq!(
        extract_verification_code(
            "Sample account security code",
            "Use 51924X as your Sample account security code.",
            false,
        )
        .as_deref(),
        Some("51924X")
    );
    assert_eq!(
        extract_verification_code(
            "Cloud Verification",
            "G-903418 is your Cloud verification code.",
            false,
        )
        .as_deref(),
        Some("903418")
    );
    assert_eq!(
        extract_verification_code("Sign-in code", "Your one-time code is 314-628.", false)
            .as_deref(),
        Some("314628")
    );
}

#[test]
fn cleans_html_emails_and_ignores_attributes_urls_ids_phones_dates_and_prices() {
    let html = r#"
        <style>.code { color: #336699; width: 600px; }</style>
        <table width="640">
          <tr><td>尊敬的测试用户（账号 ID：100022305033，手机 13800001234）：</td></tr>
          <tr><td>您的登录验证码为 <strong>641928</strong>，请在 10 分钟内输入。</td></tr>
          <tr><td>订单金额 ¥1288.00，日期 2026-11-17 14:30，详情见 <a href="https://example.invalid/auth?token=99887766">链接</a></td></tr>
        </table>
    "#;
    assert_eq!(
        extract_verification_code("登录验证", html, true).as_deref(),
        Some("641928")
    );
}

#[test]
fn never_false_positives_on_ordinary_notifications() {
    assert_eq!(
        extract_verification_code(
            "【示例云】域名续费提醒",
            "您的账号 ID：100022305033 下有域名将于 2026-11-30 到期，请访问 https://example.invalid/883920 续费。",
            false,
        ),
        None
    );
    assert_eq!(
        extract_verification_code(
            "项目周报 2026",
            "本周合并了 PR 1420，本地开发端口 5199，HTTP status code 500 已修复。",
            false,
        ),
        None
    );
    assert_eq!(
        extract_verification_code(
            "示例物流",
            "您的快件单号 77301928371，预计 18:30 送达，优惠码 SAVE2026。",
            false,
        ),
        None
    );
    assert_eq!(
        extract_verification_code(
            "设计讨论组",
            "新版界面已准备好，方便时看一下 2026 版的图标。",
            false,
        ),
        None
    );
}

#[test]
fn has_verification_clue_spots_verification_subjects_only() {
    assert!(has_verification_clue("[ExampleHub] Please verify your device", ""));
    assert!(has_verification_clue("安全登录确认", ""));
    assert!(has_verification_clue("Hello", "no-reply auth service"));
    assert!(!has_verification_clue("项目周报与下周安排", "Team Newsletter"));
}

#[test]
fn html_to_plain_text_strips_blocks_and_decodes_entities() {
    let html = "<style>body{color:red}</style><p>Hello &amp; welcome<br/>Line &lt;2&gt;</p><p>Code &#x31;&#50;</p>";
    assert_eq!(html_to_plain_text(html), "Hello & welcome\nLine <2>\nCode 12");
}
