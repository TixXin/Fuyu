use super::{redacted, secrets::redact_sensitive};

#[test]
fn sanitizes_user_home_paths_tokens_and_emails() {
    let unix = redacted(
        "err at /Users/alice/.fuyu/plugins-v3/x.mjs token=secret123 alice@example.com",
        Some("/Users/alice"),
    );
    assert_eq!(
        unix,
        "err at ~/.fuyu/plugins-v3/x.mjs token=[REDACTED] [REDACTED_EMAIL]"
    );

    let win = redacted(
        r"panic in C:\Users\Bob\AppData\Roaming\Fuyu\crash.log Authorization: Bearer abc.def",
        None,
    );
    assert_eq!(
        win,
        r"panic in ~\AppData\Roaming\Fuyu\crash.log Authorization: Bearer [REDACTED]"
    );
}

#[test]
fn redacts_escaped_backslashes_unc_file_urls_mixed_slashes_and_complex_usernames() {
    assert_eq!(
        redacted(
            r#"{"msg":"open C:\\Users\\李四\\AppData\\Roaming\\Fuyu\\crash.log failed"}"#,
            None,
        ),
        r#"{"msg":"open ~\\AppData\\Roaming\\Fuyu\\crash.log failed"}"#,
    );
    assert_eq!(
        redacted(
            r#"{"reason":"lost D:\\Homes\\张 三.dev\\gpu\\cache"}"#,
            Some(r"D:\Homes\张 三.dev"),
        ),
        r#"{"reason":"lost ~\\gpu\\cache"}"#,
    );
    assert_eq!(
        redacted(r#"path="\\\\?\\C:\\Users\\王.小明\\Desktop\\a.png""#, None,),
        r#"path="~\\Desktop\\a.png""#,
    );
    assert_eq!(
        redacted(r"open \\NAS-01\Users\赵 六\docs\note.md failed", None),
        r"open ~\docs\note.md failed",
    );
    assert_eq!(
        redacted(
            r#"{"unc":"\\\\CORP-FS\\c$\\Users\\qian.qi\\AppData\\Local\\x"}"#,
            None,
        ),
        r#"{"unc":"~\\AppData\\Local\\x"}"#,
    );
    assert_eq!(
        redacted(r"sync \\filesrv\homes\孙八\work\todo.json failed", None),
        r"sync ~\work\todo.json failed",
    );
    assert_eq!(
        redacted(r"open \\?\UNC\FILESRV\Users\周.九\secret.txt failed", None),
        r"open ~\secret.txt failed",
    );
    assert_eq!(
        redacted(
            r"read \\wsl.localhost\Ubuntu\home\wu.shi\repo\main.rs failed",
            None,
        ),
        r"read ~\repo\main.rs failed",
    );
    assert_eq!(
        redacted("mount //nas-box/Users/郑十一/share/a.txt failed", None),
        "mount ~/share/a.txt failed",
    );
    assert_eq!(
        redacted(
            "at file:///C:/Users/John%20Doe/AppData/Roaming/Fuyu/x.mjs:10:2",
            None,
        ),
        "at file:///~/AppData/Roaming/Fuyu/x.mjs:10:2",
    );
    assert_eq!(
        redacted("at file:///c:/users/张 三/Desktop/plugin.mjs:3", None),
        "at file:///~/Desktop/plugin.mjs:3",
    );
    assert_eq!(
        redacted(
            "at file:///Users/%E6%9D%8E%E5%9B%9B/.fuyu/plugins-v3/a.mjs:1",
            None
        ),
        "at file:///~/.fuyu/plugins-v3/a.mjs:1",
    );
    assert_eq!(
        redacted(
            "at file:///D:/Homes/%E5%BC%A0%20%E4%B8%89.dev/app.mjs:1",
            Some(r"D:\Homes\张 三.dev"),
        ),
        "at file:///~/app.mjs:1",
    );
    assert_eq!(
        redacted("at file://corp-pc/Users/王五.test/index.mjs:5", None),
        "at file:///~/index.mjs:5",
    );
    assert_eq!(
        redacted(r"err in c:/USERS\Alice.Wang/AppData\Local/Fuyu/a.log", None,),
        r"err in ~/AppData\Local/Fuyu/a.log",
    );
    assert_eq!(
        redacted(
            "err in /users/Bob.Chen/Library/Logs/x.log and /HOME/charlie.li/.config/x",
            None,
        ),
        "err in ~/Library/Logs/x.log and ~/.config/x",
    );
    assert_eq!(
        redacted(r#"home="C:\\Users\\Jane M. Doe" failed"#, None),
        r#"home="~" failed"#,
    );
    assert_eq!(
        redacted("Failed to read /Users/alice.smith.", None),
        "Failed to read ~.",
    );
}

#[test]
fn does_not_mangle_ordinary_prose_web_urls_or_relative_paths() {
    for ordinary in [
        "GET https://api.example.com/users/octocat/repos?page=1",
        "GET http://localhost:3000/home/dashboard",
        "bundle src/users/profile.ts and packages/home/index.tsx (step 1/3)",
        r"Users/Groups tab in Home/Office mode; ratio 2/5; C:Users\none",
        r#"JSON text {"escaped":"hello\\world","ratio":"1/2"}"#,
    ] {
        assert_eq!(redacted(ordinary, None), ordinary);
    }
    assert_eq!(
        redacted("copy /Users/alice to /Users/bob/dest failed", None),
        "copy ~ to ~/dest failed",
    );
    assert_eq!(
        redacted("err in /Users/alice at step 1/3", None),
        "err in ~ at step 1/3",
    );
    assert_eq!(
        redacted(
            "check /Users/alice2/doc when home is /Users/alice",
            Some("/Users/alice"),
        ),
        "check ~/doc when home is ~",
    );
}

#[test]
fn redacts_tokens_api_keys_passwords_url_credentials_and_emails() {
    assert_eq!(
        redact_sensitive("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.secret"),
        "Authorization: Bearer [REDACTED]"
    );
    assert_eq!(
        redact_sensitive(
            "GET https://alice:my-pass@dav.example.com/cal?api_key=abc123&token=xyz789"
        ),
        "GET https://[REDACTED]@dav.example.com/cal?api_key=[REDACTED]&token=[REDACTED]"
    );
    assert_eq!(
        redact_sensitive(r#"{"password":"s3cr3t","client_secret":"top-secret","ok":true}"#),
        r#"{"password":"[REDACTED]","client_secret":"[REDACTED]","ok":true}"#
    );
    assert_eq!(
        redact_sensitive("failed for sk-proj-1234567890abcdef and ghp_1234567890abcdef"),
        "failed for [REDACTED] and [REDACTED]"
    );
    assert_eq!(
        redact_sensitive("mail login failed for alice.smith+1@example.com (timeout)"),
        "mail login failed for [REDACTED_EMAIL] (timeout)"
    );
}

#[test]
fn a_secret_is_found_whatever_the_scheme_and_the_spelling_of_its_name() {
    for (raw, clean) in [
        (
            "Authorization: Token RealSecret123 was refused",
            "Authorization: [REDACTED] was refused",
        ),
        (
            "authorization=ApiKey RealSecret123",
            "authorization=[REDACTED]",
        ),
        (
            "Proxy-Authorization: Negotiate RealSecret123",
            "Proxy-Authorization: [REDACTED]",
        ),
        (
            "Proxy-Authorization: Basic RealSecret123",
            "Proxy-Authorization: Basic [REDACTED]",
        ),
        ("Authorization: Token", "Authorization: [REDACTED]"),
        (
            r#"{"accessToken":"RealSecret123","maxTokens":5}"#,
            r#"{"accessToken":"[REDACTED]","maxTokens":5}"#,
        ),
        ("said gsk_RealSecret1234567890abc", "said [REDACTED]"),
        ("said eyJhbGciOiJIUzI1NiJ9.RealSecret123", "said [REDACTED]"),
        ("the token limit was reached", "the token limit was reached"),
    ] {
        let once = redact_sensitive(raw);
        assert_eq!(once, clean);
        assert_eq!(redact_sensitive(&once), once);
    }
}

#[test]
fn preserves_user_paths_scoped_plugin_ids_and_ordinary_error_text() {
    let sample =
        r"Error at C:\Users\alice\.fuyu\plugins-v3\@fuyu\weather\index.mjs:12 in hotkey=Ctrl+K";
    assert_eq!(redact_sensitive(sample), sample);
    let mac_sample =
        "failed loading @fuyu/weather from /Users/alice/.fuyu/plugins-v3/node_modules (exit=1)";
    assert_eq!(redact_sensitive(mac_sample), mac_sample);
    let utf8 = "中文报错：token=secret123 邮箱 user@qq.com 路径 /Users/测试/.fuyu";
    assert_eq!(
        redact_sensitive(utf8),
        "中文报错：token=[REDACTED] 邮箱 [REDACTED_EMAIL] 路径 /Users/测试/.fuyu"
    );
}

#[test]
fn an_ordinary_line_of_the_log_stays_as_it_is() {
    for line in [
        r"C:\Users\alice\AppData\Local\Fuyu\fuyu.exe 0.5.0-beta.3+1fbb18e47 is starting",
        "built from 1fbb18e47c0d2a9b8e7f6a5b4c3d2e1f0a9b8c7d on 2026-12-25 08:24:09.123",
        r"the picture D:\my icons\tray icon@2x.png is damaged (os error 2)",
        r"unpacked C:\x\.pnpm\left-pad@1.3.0.tgz into plugins\@fuyu\notes\1.2.0",
        "Ctrl+Alt+D was pressed for the card: None",
        "the module sha256 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 is not the expected one",
        "proxy.example:8080 answered 407 after 1.25 s, request 550e8400-e29b-41d4-a716-446655440000",
        "the cover over screen 2 did not get the keyboard",
    ] {
        assert_eq!(redact_sensitive(line), line);
    }
    let raw = "written to C:\\logs for alice@example.com and bob@4xcorp.com";
    let clean = "written to C:\\logs for [REDACTED_EMAIL] and [REDACTED_EMAIL]";
    assert_eq!(redact_sensitive(raw), clean);
}

#[test]
fn redacting_already_redacted_text_leaves_it_unchanged() {
    for raw in [
        "token=abc123 [token=xyz] Authorization: Bearer eyJ.secret [Basic dXNlcjpwdw==]",
        "GET https://alice:pw@dav.example.com/cal?api_key=abc&token=xyz",
        r#"{"password":"s3cr3t","auth":"alice@example.com"}"#,
        "token=[REDACTED] [Bearer [REDACTED]] auth=\"[REDACTED_EMAIL]\"",
    ] {
        let once = redact_sensitive(raw);
        assert_eq!(redact_sensitive(&once), once, "{raw} -> {once}");
    }
}
