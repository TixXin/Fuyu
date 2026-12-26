use std::sync::mpsc;

use app_kernel::Preferences;
use app_shell_core::board::layout::Setting;
use gpui::TestAppContext;

use super::*;
use crate::{Desk, Source};

fn widget(id: &str, revision: u64) -> WidgetTarget {
    WidgetTarget {
        identity: Identity {
            place: Place::Home,
            plugin: "p".into(),
            widget: "clock".into(),
            stored_id: id.into(),
            sdk_instance: id.into(),
        },
        settings: Settings::from([
            ("seconds".into(), Setting::Flag(true)),
            ("scale".into(), Setting::Number(1.5)),
            ("zone".into(), Setting::Text("UTC".into())),
        ]),
        revision,
    }
}

fn read(identity: &Identity, _: &App) -> Result<WidgetTarget, Failure> {
    Ok(widget(&identity.stored_id, 7))
}

#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Widget(String),
    Invalid(Failure),
    Plain(Target),
    Fresh,
}

fn listen(openings: &Openings, destination: Destination) -> (Watching, mpsc::Receiver<Seen>) {
    let (send, received) = mpsc::channel();
    let watch = openings.subscribe(destination, move |opening, _| {
        let seen = match opening {
            Opening::Widget(request) => Seen::Widget(request.target().identity.stored_id.clone()),
            Opening::Conflict(_) => panic!("unexpected revision"),
            Opening::Invalid(error) => Seen::Invalid(error),
            Opening::Ordinary(target) => Seen::Plain(target),
            Opening::Fresh => Seen::Fresh,
        };
        send.send(seen).unwrap();
    });
    (watch, received)
}

#[gpui::test]
fn one_desk_delivers_only_to_the_requested_window_and_never_replays_a_widget(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let source: Arc<dyn Source> = Arc::new(Desk::new(Preferences::open(folder.path().join("settings.json")).0));
    let openings = source.widget_targets().unwrap();
    let (classic, old) = listen(openings, Destination::Classic);
    let (_fresh, new) = listen(openings, Destination::Fresh);
    cx.update(|cx| {
        let a = openings.begin(Destination::Classic, Ok(widget("A", 7)));
        let b = openings.begin(Destination::Classic, Ok(widget("B", 7)));
        assert_eq!(b.deliver(read, cx), Ok(None));
        assert_eq!(a.deliver(read, cx), Err(Failure::Superseded));
        let delayed = openings.begin(Destination::Classic, Ok(widget("B", 7)));
        openings.ordinary(&Target::Plugin("p".into()), cx);
        assert_eq!(delayed.deliver(read, cx), Err(Failure::Superseded));
        let pending = openings.begin(Destination::Classic, Ok(widget("A", 7)));
        openings.fresh(cx);
        assert_eq!(pending.deliver(read, cx), Err(Failure::Superseded));
        let here = openings.begin(Destination::Fresh, Ok(widget("A", 7)));
        assert_eq!(here.deliver(read, cx), Ok(None));
        let closed = openings.begin(Destination::Classic, Ok(widget("B", 7)));
        drop(classic);
        assert_eq!(closed.deliver(read, cx), Err(Failure::Superseded));
        let (_again, reopened) = listen(openings, Destination::Classic);
        assert!(reopened.try_recv().is_err());
        openings.ordinary(&Target::Overview, cx);
        assert_eq!(reopened.try_recv(), Ok(Seen::Plain(Target::Overview)));
    });
    assert_eq!(old.try_iter().collect::<Vec<_>>(), [Seen::Widget("B".into()), Seen::Plain(Target::Plugin("p".into()))]);
    assert_eq!(new.try_iter().collect::<Vec<_>>(), [Seen::Fresh, Seen::Widget("A".into())]);
}

#[gpui::test]
fn an_unconsumed_widget_only_falls_back_to_its_plugin_while_valid(cx: &mut TestAppContext) {
    let openings = Openings::default();
    let (_watch, fresh) = listen(&openings, Destination::Fresh);
    cx.update(|cx| {
        let first = openings.begin(Destination::Classic, Ok(widget("A", 7)));
        assert_eq!(first.deliver(read, cx), Ok(Some(Target::Plugin("p".into()))));
        let old = openings.begin(Destination::Classic, Ok(widget("A", 6)));
        assert_eq!(old.deliver(read, cx), Err(Failure::Conflict));
        let missing = openings.begin(Destination::Classic, Ok(widget("A", 7)));
        assert_eq!(missing.deliver(|_, _| Err(Failure::Missing), cx), Err(Failure::Missing));
    });
    assert!(fresh.try_recv().is_err());
}

#[gpui::test]
fn refresh_accepts_a_new_version_only_for_the_original_instance(cx: &mut TestAppContext) {
    let openings = Openings::default();
    let latest = Arc::new(Mutex::new(widget("A", 7)));
    let change = Arc::clone(&latest);
    let _watch = openings.subscribe(Destination::Classic, move |opening, cx| {
        let Opening::Conflict(mut request) = opening else { panic!("expected a conflict") };
        assert_eq!(request.target(), &widget("A", 6));
        assert_eq!(request.refresh(cx), Ok(&widget("A", 7)));
        assert_eq!(request.check(cx), Ok(()));
        *change.lock().unwrap() = widget("B", 7);
        assert_eq!(request.refresh(cx), Err(Failure::Replaced));
        assert_eq!(request.target(), &widget("A", 7));
    });
    let pending = openings.begin(Destination::Classic, Ok(widget("A", 6)));
    let read = move |_: &Identity, _: &App| Ok(latest.lock().unwrap().clone());
    assert_eq!(cx.update(|cx| pending.deliver(read, cx)), Err(Failure::Conflict));
}

#[gpui::test]
fn an_already_delivered_request_cannot_refresh_after_the_next_open(cx: &mut TestAppContext) {
    let openings = Openings::default();
    let (send, seen) = mpsc::channel();
    let _watch = openings.subscribe(Destination::Classic, move |opening, cx| {
        if let Opening::Widget(mut request) = opening {
            let send = send.clone();
            cx.defer(move |cx| {
                send.send(request.refresh(cx).map(|target| target.revision)).unwrap();
            });
        }
    });
    cx.update(|cx| {
        let first = openings.begin(Destination::Classic, Ok(widget("A", 7)));
        assert_eq!(first.deliver(read, cx), Ok(None));
        openings.ordinary(&Target::Plugin("p".into()), cx);
    });
    cx.run_until_parked();
    assert_eq!(seen.try_recv(), Ok(Err(Failure::Superseded)));
}

#[gpui::test]
fn a_missing_second_copy_supersedes_the_first_instead_of_showing_it(cx: &mut TestAppContext) {
    let openings = Openings::default();
    let (_watch, seen) = listen(&openings, Destination::Classic);
    let first = openings.begin(Destination::Classic, Ok(widget("A", 7)));
    let removed = openings.begin(Destination::Classic, Err(Failure::Missing));
    cx.update(|cx| {
        assert_eq!(removed.deliver(read, cx), Err(Failure::Missing));
        assert_eq!(first.deliver(read, cx), Err(Failure::Superseded));
    });
    assert_eq!(seen.try_iter().collect::<Vec<_>>(), [Seen::Invalid(Failure::Missing)]);
}
