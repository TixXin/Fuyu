use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use fuyu_plugin::Failure;
use fuyu_system_net::charset::FakeCharset;
use mail::AccountStatus;
use mail::address::account_key;
use serde_json::json;

use super::rig::{Rig, RigBuilder, TEST_PLUGIN, page_surface, settings_surface};

const ME: &str = "me@post.test";
const CODE: &str = "top \"secret\"";
const HOST: &str = "imap.post.test";
const NAME_GBK: &[u8] = b"\xd3\xca\xbc\xfe";

#[derive(Clone)]
struct Letter {
    uid: u32,
    seen: bool,
    header: Vec<u8>,
    structure: &'static str,
    parts: Vec<(&'static str, Vec<u8>)>,
}

struct Office {
    letters: Vec<Letter>,
    validity: u32,
    words: &'static str,
    idle: Vec<&'static str>,
    refuse: Option<(&'static str, &'static str)>,
    heard: Vec<String>,
    pending: String,
}

impl Default for Office {
    fn default() -> Self {
        Self {
            letters: (1..=2).map(plain).collect(),
            validity: 7,
            words: "IMAP4rev1 ID IDLE",
            idle: Vec::new(),
            refuse: None,
            heard: Vec::new(),
            pending: String::new(),
        }
    }
}

fn plain(uid: u32) -> Letter {
    Letter {
        uid,
        seen: uid == 1,
        header: format!("From: Ann <ann@post.test>\r\nSubject: Letter {uid}\r\n\r\n").into_bytes(),
        structure: r#"("TEXT" "PLAIN" ("CHARSET" "us-ascii") NIL NIL "7BIT" 11 1 NIL NIL NIL)"#,
        parts: vec![("TEXT", b"hello there".to_vec())],
    }
}

impl Office {
    fn hear(&mut self, data: &[u8]) -> Vec<u8> {
        self.pending.push_str(&String::from_utf8_lossy(data));
        let mut out = Vec::new();
        while let Some(end) = self.pending.find("\r\n") {
            let line: String = self.pending.drain(..end + 2).collect();
            let line = line.trim_end().to_owned();
            self.answer(&line, &mut out);
        }
        out
    }

    fn answer(&mut self, line: &str, out: &mut Vec<u8>) {
        if line == "DONE" {
            out.extend(b"A0 ignored\r\n");
            let idle = self.heard.iter().rev().find_map(|line| line.strip_suffix(" IDLE"));
            out.extend(format!("{} OK done\r\n", idle.unwrap_or("?")).bytes());
            return;
        }
        self.heard.push(line.to_owned());
        let (tag, command) = line.split_once(' ').unwrap_or((line, ""));
        if let Some((_, why)) = self.refuse.filter(|(what, _)| command.starts_with(what)) {
            out.extend(format!("{tag} {why}\r\n").bytes());
            return;
        }
        let mut say = |text: String| out.extend(text.bytes());
        let count = self.letters.len();
        match command.split(' ').next().unwrap_or_default() {
            "LOGIN" => {
                let right = r#"LOGIN "me@post.test" "top \"secret\"""#;
                if command != right {
                    say(format!("{tag} NO [AUTHENTICATIONFAILED] bad {command}\r\n"));
                    return;
                }
            }
            "CAPABILITY" => say(format!("* CAPABILITY {}\r\n", self.words)),
            "ID" => say("* ID (\"name\" \"Post\")\r\n".to_owned()),
            "EXAMINE" | "SELECT" => say(format!(
                "* FLAGS (\\Seen)\r\n* {count} EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY {}] fine\r\n",
                self.validity
            )),
            "STATUS" => {
                let unseen = self.letters.iter().filter(|letter| !letter.seen).count();
                say(format!("* STATUS \"INBOX\" (UNSEEN {unseen})\r\n"));
            }
            "IDLE" => {
                match self.idle.pop() {
                    Some(news) => say(format!("+ idling\r\n{news}")),
                    None => say(format!("{tag} NO not today\r\n")),
                }
                return;
            }
            "FETCH" => self.fetch(&command[6..], false, out),
            "UID" if command.starts_with("UID FETCH ") => self.fetch(&command[10..], true, out),
            "UID" if command == "UID SEARCH UNSEEN" => {
                let unseen = self.letters.iter().filter(|letter| !letter.seen);
                let uids: Vec<_> = unseen.map(|letter| letter.uid.to_string()).collect();
                say(format!("* SEARCH {}\r\n", uids.join(" ")));
            }
            "UID" => {
                let uids = command.split(' ').nth(2).unwrap_or_default();
                for letter in &mut self.letters {
                    letter.seen |= uids.split(',').any(|uid| uid == letter.uid.to_string());
                }
            }
            _ => {
                say(format!("{tag} BAD what\r\n"));
                return;
            }
        }
        out.extend(format!("{tag} OK fine\r\n").bytes());
    }

    fn fetch(&self, rest: &str, by_uid: bool, out: &mut Vec<u8>) {
        let (set, what) = rest.split_once(' ').unwrap_or_default();
        for (index, letter) in self.letters.iter().enumerate() {
            let number = index as u32 + 1;
            let wanted = if by_uid { letter.uid } else { number };
            let within = set.split(',').any(|range| {
                let (first, last) = range.split_once(':').unwrap_or((range, range));
                (first.parse().unwrap()..=last.parse().unwrap()).contains(&wanted)
            });
            if !within {
                continue;
            }
            out.extend(format!("* {number} FETCH (UID {}", letter.uid).bytes());
            if what.contains("FLAGS") {
                let seen = if letter.seen { "\\Seen" } else { "" };
                let date = "25-Dec-2026 08:00:00 -0500";
                out.extend(format!(" FLAGS ({seen}) INTERNALDATE \"{date}\"").bytes());
            }
            if what.contains("BODYSTRUCTURE") {
                out.extend(format!(" BODYSTRUCTURE {}", letter.structure).bytes());
            }
            if let Some(from) = what.find("BODY.PEEK[") {
                let section = &what[from + 10..];
                let section = &section[..section.find(']').unwrap()];
                let part = letter.parts.iter().find(|(part, _)| *part == section);
                let data = if section == "HEADER" { Some(&letter.header) } else { part.map(|(_, data)| data) };
                match data {
                    Some(data) => {
                        out.extend(format!(" BODY[{section}] {{{}}}\r\n", data.len()).bytes());
                        out.extend(data);
                    }
                    None => out.extend(format!(" BODY[{section}] NIL").bytes()),
                }
            }
            out.extend(b")\r\n");
        }
    }
}

type Shared = Arc<Mutex<Office>>;

fn lock(office: &Shared) -> MutexGuard<'_, Office> {
    office.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(office: Office, charset: FakeCharset) -> (Rig, Shared) {
    let builder = RigBuilder::new().locale("en").over_the_wire(charset);
    let account = json!({ "email": ME, "imapHost": HOST, "enabled": true });
    let builder = builder.state(json!({ "imported": true, "activeEmail": ME, "accounts": [account] }));
    builder.secrets.put(TEST_PLUGIN, &account_key(ME), CODE);
    let office = Arc::new(Mutex::new(office));
    let server = office.clone();
    builder.tls.serve(HOST, move |_, heard| match heard {
        [] => b"* OK Post ready\r\n".to_vec(),
        heard => lock(&server).hear(heard),
    });
    (builder.build(), office)
}

fn subjects(rig: &Rig) -> Vec<(u32, String, bool)> {
    let runtime = rig.fake.plugin().runtime_of(ME).unwrap();
    let items = runtime.items.iter();
    items.map(|item| (item.uid, item.subject.clone(), item.unread)).collect()
}

fn page_text(rig: &mut Rig) -> String {
    rig.fake.texts(&page_surface()).join(" ")
}

#[test]
fn a_mailbox_is_read_and_waited_on_over_one_connection() {
    let mut office = Office {
        idle: vec!["* 3 EXISTS\r\n"],
        ..Office::default()
    };
    office.letters[1].header =
        b"From: =?GB2312?B?08q8/g==?= <a@b.test>\r\nSubject: =?gbk?Q?=D3=CA=BC=FE?=\r\n\r\n".to_vec();
    let known = FakeCharset::default().knowing("GB2312", NAME_GBK, "邮件");
    let (rig, office) = open(office, known.knowing("gbk", NAME_GBK, "邮件"));

    assert_eq!(subjects(&rig), [(2, "邮件".to_owned(), true), (1, "Letter 1".to_owned(), false)]);
    let runtime = rig.fake.plugin().runtime_of(ME).unwrap();
    assert_eq!((runtime.status, runtime.unread_count), (AccountStatus::Connected, Some(1)));
    assert_eq!(runtime.items[0].received_at_ms, Some(1_798_203_600_000));
    assert!(runtime.supports_idle && runtime.idle_rejected);
    let heard = lock(&office).heard.join("\n");
    assert_eq!(heard.matches("LOGIN").count(), 1, "{heard}");
    assert_eq!(heard.matches(" ID (\"name\" \"fuyu\"").count(), 1);
    assert_eq!(heard.matches(" IDLE").count(), 2);
    assert_eq!(heard.matches("BODY.PEEK[HEADER]").count(), 1, "{heard}");
    assert_eq!((rig.tls.asked().len(), rig.tls.open()), (1, 1));
    assert_eq!(rig.tls.asked()[0].port, 993);
}

#[test]
fn a_new_letter_is_fetched_alone_and_a_dead_connection_is_replaced() {
    let (mut rig, office) = open(Office::default(), FakeCharset::default());
    lock(&office).letters.push(plain(5));
    lock(&office).heard.clear();
    rig.tls.cut(HOST);
    rig.fake.click(&page_surface(), "Refresh");
    assert_eq!(subjects(&rig).iter().map(|item| item.0).collect::<Vec<_>>(), [5, 2, 1]);
    assert!(lock(&office).heard.iter().any(|line| line.contains("UID FETCH 5 (BODY.PEEK[HEADER]")));
    assert_eq!((rig.tls.asked().len(), rig.tls.open()), (2, 1));

    lock(&office).validity = 8;
    rig.fake.click(&page_surface(), "Refresh");
    assert_eq!(rig.fake.plugin().runtime_of(ME).unwrap().items[0].id, "8:5");
}

#[test]
fn letters_attachments_and_pictures_arrive_whole() {
    let html = "<p>=CE=D2 <img src=3D\"cid:pic\"></p>";
    let mixed = Letter {
        uid: 9,
        seen: false,
        header: b"From: Bo <bo@post.test>\r\nSubject: Report\r\nMessage-ID: <r@post.test>\r\n\r\n".to_vec(),
        structure: r#"(("TEXT" "HTML" ("CHARSET" "gb2312") NIL NIL "QUOTED-PRINTABLE" 60 1 NIL NIL NIL)("IMAGE" "PNG" NIL "<pic>" NIL "BASE64" 12 NIL ("INLINE" NIL) NIL)("APPLICATION" "PDF" ("NAME" "=?GB2312?B?08q8/g==?=.pdf") NIL NIL "BASE64" 40 NIL ("ATTACHMENT" ("FILENAME" "=?GB2312?B?08q8/g==?=.pdf")) NIL) "MIXED" ("BOUNDARY" "b") NIL NIL)"#,
        parts: vec![
            ("1", html.as_bytes().to_vec()),
            ("2", STANDARD.encode("picture!").into_bytes()),
            ("3", STANDARD.encode("a small pdf").into_bytes()),
        ],
    };
    let mut office = Office::default();
    office.letters.push(mixed);
    let read = "<p>我 <img src=\"cid:pic\"></p>";
    let known = FakeCharset::default().knowing("GB2312", NAME_GBK, "邮件");
    let known = known.knowing("gb2312", b"<p>\xce\xd2 <img src=\"cid:pic\"></p>", read);
    let (mut rig, office) = open(office, known);
    let page = page_surface();
    rig.fake.tap(&page, "7:9");
    let text = page_text(&mut rig);
    assert!(text.contains('我') && text.contains("邮件.pdf") && text.contains("1 inline images loaded"), "{text}");

    rig.fake.click(&page, "Save");
    let saved = rig.blob.saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].path, "C:/Users/test/Downloads/邮件.pdf");

    assert!(!lock(&office).letters[2].seen);
    rig.fake.click(&page, "Mark as read");
    assert!(lock(&office).letters[2].seen);
    let heard = lock(&office).heard.join("\n");
    assert!(heard.contains("SELECT \"INBOX\"") && heard.contains("UID STORE 9 +FLAGS.SILENT (\\Seen)"));
    assert!(!heard.contains("BODY["), "nothing may be marked as read by reading it");
    assert_eq!(heard.matches("LOGIN").count(), 1);

    lock(&office).letters.pop();
    rig.fake.click(&page, "Reply");
    assert!(page_text(&mut rig).contains("removed"));
}

#[test]
fn what_goes_wrong_is_told_apart_and_never_repeats_the_code() {
    let refusing = |why| Office {
        refuse: Some(("LOGIN", why)),
        ..Office::default()
    };
    let error = |rig: &Rig| rig.fake.plugin().runtime_of(ME).unwrap().error.clone().map(|error| error.code_key().to_owned());
    for (why, wanted) in [
        ("NO [AUTHENTICATIONFAILED] wrong top \"secret\"", "error.imapRefused"),
        ("NO risky login, see the help page", "error.imapRefused"),
        ("NO login frequency limited", "error.rateLimited"),
    ] {
        let (rig, _office) = open(refusing(why), FakeCharset::default());
        assert_eq!(error(&rig).as_deref(), Some(wanted), "{why}");
        assert_eq!(rig.tls.open(), 0);
    }
    let (rig, _office) = open(
        Office {
            refuse: Some(("EXAMINE", "NO sorry me@post.test top \"secret\" is away")),
            ..Office::default()
        },
        FakeCharset::default(),
    );
    let shown = format!("{:?}", rig.fake.plugin().runtime_of(ME).unwrap().error);
    assert!(shown.contains("EXAMINE") && !shown.contains("secret"), "{shown}");

    for (code, message, wanted) in [
        ("certificate", "not trusted", "error.tlsCert"),
        ("no-host", "nothing", "error.dns"),
        ("refused", "nothing", "error.portBlocked"),
        ("proxy", "the proxy said 407", "error.proxyAuth"),
        ("proxy", "cannot connect to the proxy: x", "error.proxyUnreachable"),
        ("unreachable", "offline", "error.offline"),
        ("timeout", "slow", "error.timeout"),
        ("failed", "hung up", "error.resetDirect"),
    ] {
        let (mut rig, _office) = open(Office::default(), FakeCharset::default());
        rig.tls.cut(HOST);
        rig.tls.refuse(HOST, Failure::new(code, message));
        rig.fake.click(&page_surface(), "Refresh");
        assert_eq!(error(&rig).as_deref(), Some(wanted), "{code} {message}");
    }
}

#[test]
fn pausing_a_mailbox_hangs_up() {
    let (mut rig, office) = open(Office::default(), FakeCharset::default());
    assert_eq!(rig.tls.open(), 1);
    rig.fake.click(&settings_surface(), "Pause receiving");
    assert_eq!(rig.tls.open(), 0);
    lock(&office).idle.push("");
    rig.fake.click(&settings_surface(), "Resume receiving");
    assert_eq!(rig.tls.open(), 1);
    assert_eq!(lock(&office).heard.iter().filter(|line| line.contains("LOGIN")).count(), 2);
}

fn smtp(ways: &'static str, refuse: &'static str, heard: Arc<Mutex<String>>) -> impl FnMut(u64, &[u8]) -> Vec<u8> {
    let mut in_letter = false;
    let mut in_auth = 0;
    move |_, data| {
        let text = String::from_utf8_lossy(data).into_owned();
        heard.lock().unwrap().push_str(&text);
        let say = |text: String| text.into_bytes();
        if text.is_empty() {
            return say("220-hello\r\n220 there\r\n".to_owned());
        }
        if in_letter {
            in_letter = !text.ends_with("\r\n.\r\n");
            return say(if in_letter { "" } else { "250 taken\r\n" }.to_owned());
        }
        if !refuse.is_empty() && text.starts_with(&refuse[..4]) {
            return say(format!("{}\r\n", &refuse[5..]));
        }
        if in_auth > 0 {
            in_auth -= 1;
            return say(if in_auth > 0 { "334 more\r\n" } else { "235 in\r\n" }.to_owned());
        }
        say(match text.split([' ', '\r']).next().unwrap() {
            "EHLO" => format!("250-post\r\n250-AUTH {ways}\r\n250 8BITMIME\r\n"),
            "AUTH" if text.starts_with("AUTH LOGIN") => {
                in_auth = 2;
                "334 name\r\n".to_owned()
            }
            "AUTH" => "235 in\r\n".to_owned(),
            "DATA" => {
                in_letter = true;
                "354 go\r\n".to_owned()
            }
            _ => "250 ok\r\n".to_owned(),
        })
    }
}

fn write_letter(rig: &mut Rig) -> String {
    let page = page_surface();
    rig.fake.click(&page, "Compose");
    rig.fake.type_into(&page, "compose-to", "bo@post.test, cy@post.test");
    rig.fake.type_into(&page, "compose-subject", "嗨");
    rig.fake.type_into(&page, "compose-body", ".dots\nand 字");
    rig.fake.click(&page, "Send");
    page_text(rig)
}

#[test]
fn a_letter_is_handed_to_every_recipient() {
    for ways in ["PLAIN LOGIN", "LOGIN"] {
        let (mut rig, _office) = open(Office::default(), FakeCharset::default());
        let heard = Arc::new(Mutex::new(String::new()));
        rig.tls.serve("smtp.post.test", smtp(ways, "", heard.clone()));
        write_letter(&mut rig);
        let heard = heard.lock().unwrap().clone();
        let packed = |text: &str| STANDARD.encode(text);
        if ways == "LOGIN" {
            assert!(heard.contains(&format!("AUTH LOGIN\r\n{}\r\n{}\r\n", packed(ME), packed(CODE))));
        } else {
            assert!(heard.contains(&packed(&format!("\0{ME}\0{CODE}"))));
        }
        assert!(heard.contains("MAIL FROM:<me@post.test>\r\nRCPT TO:<bo@post.test>\r\nRCPT TO:<cy@post.test>\r\nDATA\r\nDate: "));
        assert!(heard.contains("\r\nMessage-ID: <") && heard.contains("@post.test>\r\nFrom: me@post.test\r\n"));
        assert!(heard.contains(&packed(".dots\r\nand 字")), "{heard}");
        assert!(heard.ends_with("\r\n.\r\nQUIT\r\n"));
        assert_eq!(rig.tls.asked().last().unwrap().port, 465);
        assert_eq!(rig.tls.open(), 1);
    }
}

#[test]
fn a_letter_that_is_refused_stays_and_says_why() {
    for (refuse, wanted) in [
        ("AUTH 535 wrong code", "refused sending"),
        ("RCPT 550 no such user", "refused sending"),
        ("MAIL 451 too many letters, try again later", "rate-limiting"),
    ] {
        let (mut rig, _office) = open(Office::default(), FakeCharset::default());
        rig.tls.serve("smtp.post.test", smtp("PLAIN", refuse, Arc::default()));
        let text = write_letter(&mut rig);
        assert!(text.contains(wanted), "{refuse}: {text}");
        assert_eq!(rig.fake.plugin().compose.as_ref().unwrap().body, ".dots\nand 字");
    }
}
