use std::sync::Arc;

use calendar::fetch::{Services, Task, caldav, ics_url, scrub};
use calendar::ics::Window;
use calendar::model::Source;
use fuyu_system_machine::secrets::FakeSecrets;
use fuyu_system_net::net::{Chunk, FakeNet, Request};

const BASE: &str = "https://caldav.example.com";

fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

fn answer(net: &FakeNet, status: u16, body: &str) {
    net.answer(vec![
        Chunk::Head { status, url: String::new(), headers: Vec::new(), not_modified: false, validators: Default::default() },
        Chunk::Text { text: body.to_owned() },
        Chunk::End { bytes: body.len() as u64 },
    ]);
}

fn responses(inner: &str) -> String {
    format!(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{inner}</d:multistatus>"#)
}

fn response(href: &str, prop: &str) -> String {
    format!("<d:response><d:href>{href}</d:href><d:propstat><d:prop>{prop}</d:prop></d:propstat></d:response>")
}

fn calendar_at(href: &str, name: &str) -> String {
    response(href, &format!("<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>{name}</d:displayname>"))
}

fn home(href: &str) -> String {
    response("/", &format!("<c:calendar-home-set><d:href>{href}</d:href></c:calendar-home-set>"))
}

fn data(title: &str) -> String {
    let event = format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{title}\nSUMMARY:{title}\nDTSTART:20270115T090000Z\nDTEND:20270115T100000Z\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    response(&format!("/home/work/{title}.ics"), &format!("<c:calendar-data>{event}</c:calendar-data>"))
}

fn read(net: &Arc<FakeNet>, url: &str) -> Result<calendar::fetch::Fetched, calendar::model::Problem> {
    let services = Services { net: net.clone(), secrets: Arc::new(FakeSecrets::default()) };
    let source = Source { id: "cal-1".into(), kind: "caldav".into(), name: "工作".into(), url: url.into(), username: "me@example.com".into(), ..Source::default() };
    let window = Window { from: 1_798_000_000_000, to: 1_803_000_000_000 };
    let task = Task { source, secret: None, window, offset: 480 };
    run(caldav::read(&services, &task, "app-password"))
}

fn paths(asked: &[Request]) -> Vec<String> {
    asked.iter().map(|request| format!("{} {}", request.method, caldav::path_of(&request.url))).collect()
}

#[test]
fn walks_from_the_principal_to_the_events() {
    let net = Arc::new(FakeNet::default());
    let principal = response("/", "<d:current-user-principal><d:href>/p/me/</d:href></d:current-user-principal>");
    answer(&net, 207, &responses(&principal));
    answer(&net, 207, &responses(&home("/home/")));
    answer(&net, 207, &responses(&calendar_at("/home/work/", "项目")));
    answer(&net, 207, &responses(&data("评审")));
    let fetched = read(&net, BASE).expect("read");
    assert_eq!(fetched.events.len(), 1);
    assert_eq!((fetched.events[0].title.as_str(), fetched.events[0].calendar.as_str()), ("评审", "项目"));
    assert_eq!(fetched.calendars[0].name, "项目");
    assert_eq!(paths(&net.asked()), ["PROPFIND /", "PROPFIND /p/me/", "PROPFIND /home/", "REPORT /home/work/"]);
    let auth = &net.asked()[0].headers;
    assert!(auth.iter().any(|(name, value)| name == "Authorization" && value.starts_with("Basic ")));
}

#[test]
fn a_server_that_refuses_the_time_query_is_asked_for_the_items_in_batches() {
    let net = Arc::new(FakeNet::default());
    answer(&net, 207, &responses(&home("/home/")));
    answer(&net, 207, &responses(&calendar_at("/home/work/", "项目")));
    answer(&net, 400, "");
    let items = [calendar_at("/home/work/", "项目"), response("/home/work/a.ics", "<d:resourcetype/>")].concat();
    answer(&net, 207, &responses(&items));
    answer(&net, 207, &responses(&data("站会")));
    let fetched = read(&net, BASE).expect("read");
    assert_eq!(fetched.events.len(), 1);
    assert_eq!(paths(&net.asked())[2..], ["REPORT /home/work/", "PROPFIND /home/work/", "REPORT /home/work/"]);
}

#[test]
fn a_root_that_says_nothing_leads_to_the_well_known_address() {
    let net = Arc::new(FakeNet::default());
    answer(&net, 404, "");
    answer(&net, 207, &responses(&home("/home/")));
    answer(&net, 207, &responses(&calendar_at("/home/work/", "项目")));
    answer(&net, 207, &responses(""));
    assert!(read(&net, BASE).expect("read").events.is_empty());
    assert_eq!(paths(&net.asked())[1], "PROPFIND /.well-known/caldav");
}

#[test]
fn a_wrong_password_is_said_as_one() {
    let net = Arc::new(FakeNet::default());
    answer(&net, 401, "");
    assert_eq!(read(&net, BASE).expect_err("refused").code, "calendar.login");
    assert_eq!(net.asked().len(), 1);
}

#[test]
fn the_password_is_never_sent_to_another_site_or_over_plain_http() {
    let net = Arc::new(FakeNet::default());
    answer(&net, 207, &responses(&home("https://elsewhere.example.net/home/")));
    assert_eq!(read(&net, BASE).expect_err("refused").code, "calendar.address");
    assert_eq!(net.asked().len(), 1);
    assert_eq!(read(&net, "http://caldav.example.com").expect_err("refused").code, "calendar.https");
    assert_eq!(net.asked().len(), 1);
}

#[test]
fn details_leave_out_links_and_passwords() {
    let said = scrub("GET https://example.com/private/key.ics failed for app-password", &["app-password"]);
    assert!(!said.contains("example.com") && !said.contains("app-password"), "{said}");
}

#[test]
fn links_become_https_or_are_refused() {
    assert_eq!(ics_url(" webcal://example.com/a.ics ").expect("link"), "https://example.com/a.ics");
    assert_eq!(ics_url("http://example.com/a.ics").expect_err("plain").code, "calendar.linkScheme");
    assert_eq!(ics_url("a.ics").expect_err("not a link").code, "calendar.link");
}
