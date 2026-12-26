use crate::code::find;

fn code(title: &str, body: &str) -> Option<String> {
    find(title, body)
}

#[test]
fn finds_codes_in_chinese_and_english() {
    let cases = [
        (
            "【青禾书店】登录验证码 418209，有效时间为 5 分钟，客服电话 4001001111",
            "",
            "418209",
        ),
        (
            "[Harbor] Please verify your device",
            "Verification code: 726305\nIf you did not ask for this in 2026, ignore it.",
            "726305",
        ),
        (
            "Harbor account security code",
            "Use 51924X as your Harbor account security code.",
            "51924X",
        ),
        (
            "Harbor",
            "G-903418 is your Harbor verification code.",
            "903418",
        ),
        ("Sign-in code", "Your one-time code is 314-628.", "314628"),
        (
            "青禾书店",
            "您的动态码是 4821 0937，请勿告诉别人",
            "48210937",
        ),
        (
            "青禾书店",
            "【青禾书店】7315（短信登录验证码），60秒内有效",
            "7315",
        ),
        ("Harbor", "your Harbor code is 5502", "5502"),
        ("Harbor", "Your code: 90817", "90817"),
        ("Harbor", "OTP 660124 expires in 3 minutes", "660124"),
        (
            "登录验证",
            "尊敬的用户（账号 ID：100022305033，手机 13800001234）：您的登录验证码为 641928，请在 10 分钟内输入。订单金额 ¥1288.00，日期 2026-11-17 14:30，详情见 https://example.com/auth?token=99887766",
            "641928",
        ),
    ];
    for (title, body, wanted) in cases {
        assert_eq!(code(title, body).as_deref(), Some(wanted), "{title} {body}");
    }
}

#[test]
fn finds_nothing_in_ordinary_messages() {
    let cases = [
        (
            "【远山云】域名续费提醒",
            "您的账号 ID：100022305033 下有域名将于 2026-11-30 到期，请访问 https://example.com/883920 续费。",
        ),
        (
            "项目周报 2026",
            "本周合并了 PR 1420，本地开发端口 5199，HTTP status code 500 已修复。",
        ),
        (
            "飞鸟物流",
            "您的快件单号 77301928371，预计 18:30 送达，优惠码 SAVE2026。",
        ),
        (
            "设计讨论组",
            "新版界面已准备好，方便时看一下 2026 版的图标。",
        ),
        ("小林", "验证码发你了吗"),
        ("小林", "开启 2FA code 之后用 SHA256"),
        ("小林", "验证码 12 位，有 3000 元额度，发到 lin@example.com"),
        ("Harbor", "error code 4042, zip code 90210"),
        ("", ""),
    ];
    for (title, body) in cases {
        assert_eq!(code(title, body), None, "{title} {body}");
    }
}

#[test]
fn takes_the_nearest_and_needs_it_near() {
    assert_eq!(
        code("", "工号 8831 的同事，你的验证码是 2207").as_deref(),
        Some("2207")
    );
    let far = format!("验证码{}4821", "很".repeat(90));
    assert_eq!(code("", &far), None);
    assert_eq!(code("", "验证码 2026").as_deref(), Some("2026"));
    assert_eq!(
        code(
            "",
            "验证码已经发到手机上了，请留意一下新的短信通知内容 2026"
        ),
        None
    );
}

#[test]
fn a_very_long_text_is_cut_off() {
    let long = format!("{} 验证码 4821", "字".repeat(12_000));
    assert_eq!(code("", &long), None);
}
