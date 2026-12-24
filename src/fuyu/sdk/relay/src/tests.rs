use std::time::Duration;

use crate::message::{Request, VERSION, new_id};
use crate::pending::{Arrival, Pending, Refusal, digest};
use crate::{bash_hook, home_of_program, plain_hook, qwen_hook};

const LONG: Duration = Duration::from_secs(120);

fn request(command: &str) -> Request {
    Request {
        version: VERSION,
        id: new_id().unwrap(),
        channel: "approval".to_owned(),
        args: vec!["codex".to_owned()],
        wait: true,
        body: command.as_bytes().to_vec(),
        ..Request::default()
    }
}

#[test]
fn a_reconnect_keeps_the_card_and_its_clock() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    let Arrival::New(card) = pending.arrive(&asked, 1_000) else { panic!("no card") };
    pending.away(&asked.id, 5_000);
    assert!(matches!(pending.arrive(&asked, 9_000), Arrival::Again));
    assert!(pending.lapsed(60_000).is_empty());
    assert_eq!(pending.decide(&asked.id, &card.digest, None, 121_000), Err(Refusal::Late));
    assert_eq!(pending.lapsed(121_000), vec![asked.id.clone()]);
}

#[test]
fn a_relay_that_stays_away_loses_its_card() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    pending.arrive(&asked, 1_000);
    pending.away(&asked.id, 2_000);
    assert_eq!(pending.decide(&asked.id, &digest(&asked), None, 3_000), Err(Refusal::Away));
    assert!(pending.lapsed(16_000).is_empty());
    assert_eq!(pending.lapsed(17_000), vec![asked.id.clone()]);
    assert!(matches!(pending.arrive(&asked, 18_000), Arrival::Answered(None)));
}

#[test]
fn an_id_cannot_be_used_for_other_content_or_twice() {
    let mut pending = Pending::new(None, LONG);
    let asked = request("ls");
    let Arrival::New(card) = pending.arrive(&asked, 0) else { panic!("no card") };
    let mut changed = asked.clone();
    changed.body = b"rm -rf /".to_vec();
    assert!(matches!(pending.arrive(&changed, 1), Arrival::Refused));
    assert_ne!(digest(&changed), card.digest);
    pending.decide(&asked.id, &card.digest, Some(b"allow".to_vec()), 2).unwrap();
    assert!(matches!(pending.arrive(&asked, 3), Arrival::Answered(Some(answer)) if answer == b"allow"));
    pending.delivered(&asked.id);
    assert!(matches!(pending.arrive(&asked, 4), Arrival::Refused));
    assert_eq!(pending.decide(&asked.id, &card.digest, None, 5), Err(Refusal::Settled));
}

#[test]
fn a_restarted_app_keeps_the_arrival_time() {
    let home = std::env::temp_dir().join(format!("fuyu-relay-test-{}", new_id().unwrap()));
    std::fs::create_dir_all(&home).unwrap();
    let asked = request("ls");
    Pending::new(Some(&home), LONG).arrive(&asked, 1_000);
    let Arrival::New(card) = Pending::new(Some(&home), LONG).arrive(&asked, 50_000) else { panic!("no card") };
    assert_eq!(card.arrived_ms, 1_000);
    let mut other = asked.clone();
    other.body = b"other".to_vec();
    Pending::new(Some(&home), LONG).arrive(&asked, 1_000);
    assert!(matches!(Pending::new(Some(&home), LONG).arrive(&other, 50_000), Arrival::Refused));
    std::fs::remove_dir_all(home).ok();
}

#[test]
fn a_hook_names_every_program_in_full_and_quotes_the_path() {
    let plain = plain_hook(r"C:\Windows\system32", r"C:\Users\a b\it's\bin\fuyu.exe", &["relay", "approval", "codex"]);
    assert!(plain.starts_with("C:/Windows/system32/WindowsPowerShell/v1.0/powershell.exe -NoProfile "));
    assert!(plain.contains("& 'C:/Users/a b/it''s/bin/fuyu.exe' relay approval codex"));
    let percent = plain_hook(r"C:\Windows\system32", r"C:\a%TEMP%\$x\bin\fuyu.exe", &["relay"]);
    assert!(percent.contains("('C:/a'+[char]37+'TEMP'+[char]37+'/'+[char]36+'x/bin/fuyu.exe')"));
    assert_eq!(
        bash_hook(r"C:\a's\bin\fuyu.exe", &["relay", "running"]),
        r"[ -f 'C:/a'\''s/bin/fuyu.exe' ] && 'C:/a'\''s/bin/fuyu.exe' relay running 2>/dev/null; exit 0"
    );
}

#[test]
fn qwen_gets_quotes_only_when_the_short_name_needs_them() {
    let args = ["relay", "approval", "qwen"];
    assert_eq!(qwen_hook(r"C:\a b\fuyu.exe", r"C:\AB~1\fuyu.exe", &args), "C:/AB~1/fuyu.exe relay approval qwen");
    assert_eq!(qwen_hook(r"C:\R&D\fuyu.exe", r"C:\R&D\fuyu.exe", &args), "\"C:/R&D/fuyu.exe\" relay approval qwen");
}

#[test]
fn only_a_relay_in_bin_has_a_home() {
    let home = std::path::Path::new("x").join("home");
    assert_eq!(home_of_program(&home.join("bin").join("fuyu.exe")), Some(home.clone()));
    assert_eq!(home_of_program(&home.join("fuyu.exe")), None);
}
