use std::time::{Duration, Instant};

use fuyu_system_sound::media_session::{Can, Playback, Repeat, Sessions};

use super::{
    super::{
        Device, Media, Output, Program, Signal,
        tests::fake::{Ear, quick, until},
    },
    script::{Player, parse},
    *,
};

const SONG: &str = r#"{"type":"data","diff":false,"payload":{"bundleIdentifier":"com.example.tunes","processIdentifier":7,"title":"Made up","artist":"Someone","playing":true,"playbackRate":1,"durationMicros":200000000,"elapsedTimeMicros":10000000,"timestampEpochMicros":1000000,"shuffleMode":1,"repeatMode":3,"artworkData":"AQID"}}"#;

fn at_ms(front: &mut Front, line: &str, now: i64) -> Option<Signal> {
    front.hear(line, now, || 9)
}

fn diff(payload: &str) -> String {
    format!(r#"{{"type":"data","diff":true,"payload":{payload}}}"#)
}

#[test]
fn what_the_system_plays_is_read_from_the_adapter() {
    let mut front = Front::default();
    assert_eq!(at_ms(&mut front, SONG, 5_000), Some(Signal::Sessions));
    assert_eq!((front.key, front.app().as_str()), (9, "com.example.tunes"));
    let song = front.song();
    assert_eq!(song.track.title, "Made up");
    assert!(song.artwork);
    assert_eq!(front.picture(), Some(vec![1, 2, 3]));
    let playing = front.playing(false);
    assert_eq!(playing.playback, Playback::Playing);
    assert_eq!(
        (playing.shuffle, playing.repeat),
        (Some(false), Some(Repeat::All))
    );
    assert!(playing.can.seek && playing.can.next && playing.can.shuffle);
    let timeline = playing.timeline.expect("a timeline");
    assert_eq!(
        (timeline.position_ms, timeline.duration_ms, timeline.at_ms),
        (10_000, 200_000, Some(1_000))
    );
}

#[test]
fn a_change_names_what_to_read_again() {
    let mut front = Front::default();
    at_ms(&mut front, SONG, 0);
    let mut tell = |payload: &str| front.hear(&diff(payload), 1, || 10);
    assert_eq!(tell(r#"{"playing":true}"#), None);
    assert_eq!(tell(r#"{"playing":false}"#), Some(Signal::Playing(9)));
    assert_eq!(tell(r#"{"artworkData":"BAUG"}"#), Some(Signal::Song(9)));
    assert_eq!(tell(r#"{"title":"Next"}"#), Some(Signal::Song(9)));
    assert_eq!(tell(r#"{"artworkData":" BA\nUG\n"}"#), Some(Signal::Song(9)));
    assert_eq!(
        tell(r#"{"bundleIdentifier":"com.example.other"}"#),
        Some(Signal::Sessions)
    );
    assert_eq!(tell(r#"{"title":null}"#), Some(Signal::Sessions));
    assert_eq!(tell("7"), None);
    assert_eq!(front.picture(), Some(vec![4, 5, 6]), "line breaks inside are passed over");
    assert!(front.song().artwork);
    assert_eq!(front.hear("not json", 1, || 11), None);
    let empty = r#"{"type":"data","diff":false,"payload":{}}"#;
    at_ms(&mut front, empty, 2);
    assert!(!front.is_there() && !front.song().artwork);
}

#[test]
fn a_player_the_system_does_not_name_takes_no_button() {
    let mut front = Front::default();
    at_ms(&mut front, SONG, 0);
    at_ms(&mut front, &diff(r#"{"bundleIdentifier":null}"#), 1);
    assert!(front.is_there() && !front.is_known());
    assert_eq!(front.playing(false).can, Can::default());
    let parent = diff(r#"{"parentApplicationBundleIdentifier":"com.example.browser"}"#);
    at_ms(&mut front, &parent, 2);
    assert_eq!(front.app(), "com.example.browser");
    let own = diff(&format!(
        r#"{{"processIdentifier":{}}}"#,
        std::process::id()
    ));
    at_ms(&mut front, &own, 3);
    assert!(!front.is_there());
}

#[test]
fn a_position_without_a_time_counts_from_when_it_came() {
    let mut front = Front::default();
    let bare = r#"{"type":"data","diff":false,"payload":{"title":"A","playing":true,"elapsedTime":3.5,"playbackRate":0}}"#;
    at_ms(&mut front, bare, 42);
    at_ms(&mut front, &diff(r#"{"prohibitsSkip":true}"#), 99);
    let playing = front.playing(false);
    assert_eq!(playing.playback, Playback::Paused);
    let timeline = playing.timeline.expect("a timeline");
    assert_eq!((timeline.position_ms, timeline.at_ms), (3_500, Some(42)));
    at_ms(&mut front, &diff(r#"{"elapsedTime":9}"#), 100);
    assert_eq!(
        front.playing(false).timeline.and_then(|told| told.at_ms),
        Some(100)
    );
}

#[test]
fn an_answer_of_a_script_becomes_a_player() {
    let line = "playing\tMade up\tSomeone\tRecord\t215000\t12,5\n";
    let told = parse(Player::Spotify, line, 7).expect("a player");
    assert!(told.playing);
    assert_eq!(told.track.album, "Record");
    assert_eq!(
        (told.timeline.duration_ms, told.timeline.position_ms),
        (215_000, 12_500)
    );
    let music = parse(Player::Music, "paused\tMade up\t\t\t215.2\t3", 7).expect("a player");
    assert_eq!(
        (music.playing, music.timeline.duration_ms),
        (false, 215_200)
    );
    assert_eq!(parse(Player::Music, "\n", 7), None);
    assert_eq!(parse(Player::Music, "paused\t\ta\tb\t1\t1", 7), None);
}

#[test]
fn the_adapter_is_looked_for_in_the_given_folder() {
    let dir = app_system_base::test_dir::TestDir::new("media-adapter");
    assert!(!Bundled::new(None).has_adapter());
    assert!(!Bundled::new(Some(dir.path().into())).has_adapter());
    let framework = dir.path().join(FRAMEWORK);
    std::fs::create_dir_all(framework.join("Resources")).expect("a folder");
    std::fs::write(framework.join(SCRIPT), "").expect("a file");
    let tools = Bundled::new(Some(dir.path().into()));
    assert!(tools.has_adapter());
    let command = tools.adapter(&["send".into(), "2".into()]);
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args[0], framework.join(SCRIPT));
    assert_eq!(args[1], framework);
    assert_eq!(args[2..], ["send", "2"]);
    let stream = tools.stream();
    assert_eq!(stream.get_args().last(), Some("--micros".as_ref()));
    let script = tools.script("say");
    assert_eq!(script.get_args().collect::<Vec<_>>(), ["-e", "say"]);
}

struct Pretend {
    folder: PathBuf,
    asked: Mutex<Vec<String>>,
    streams: AtomicU32,
    sounding: Mutex<Option<String>>,
    sounding_checks: AtomicU32,
}

fn shell(text: &str) -> Command {
    if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/d", "/c", text]);
        command
    } else {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", text]);
        command
    }
}

impl Pretend {
    fn new(dir: &app_system_base::test_dir::TestDir) -> Arc<Self> {
        Arc::new(Self {
            folder: dir.path().into(),
            asked: Mutex::default(),
            streams: AtomicU32::new(0),
            sounding: Mutex::default(),
            sounding_checks: AtomicU32::new(0),
        })
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder.join(name), text).expect("written");
    }

    fn print(&self, name: &str) -> String {
        let show = if cfg!(windows) { "type" } else { "cat" };
        format!("{show} {name}")
    }

    fn asked(&self) -> Vec<String> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn note(&self, what: String) {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(what);
    }
}

impl Tools for Pretend {
    fn has_adapter(&self) -> bool {
        true
    }

    fn stream(&self) -> Command {
        self.streams.fetch_add(1, Ordering::SeqCst);
        let wait = if cfg!(windows) {
            "more >nul"
        } else {
            "cat >/dev/null"
        };
        let text = if self.folder.join("stream").exists() {
            format!("{} && {wait}", self.print("stream"))
        } else {
            "exit 1".to_owned()
        };
        let mut command = shell(&text);
        command.current_dir(&self.folder);
        command
    }

    fn adapter(&self, args: &[String]) -> Command {
        self.note(args.join(" "));
        let mut command = shell(&self.print("answer"));
        command.current_dir(&self.folder);
        command
    }

    fn script(&self, text: &str) -> Command {
        let told = if text.contains("current track") {
            if text.contains("Music") {
                "music"
            } else {
                "spotify"
            }
        } else {
            self.note(text.to_owned());
            "answer"
        };
        let deny = self.folder.join(format!("{told}.deny"));
        let cmd = if deny.exists() {
            if cfg!(windows) {
                "echo execution error: Not authorized (-1743) 1>&2 && exit 1".to_owned()
            } else {
                "echo 'execution error: Not authorized (-1743)' >&2; exit 1".to_owned()
            }
        } else {
            self.print(told)
        };
        let mut command = shell(&cmd);
        command.current_dir(&self.folder);
        command
    }

    fn is_sounding(&self, _: Option<i32>, app: &str, bundle_id: &str) -> bool {
        self.sounding_checks.fetch_add(1, Ordering::SeqCst);
        self.sounding
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_deref()
            .is_some_and(|name| name == app || name == bundle_id)
    }
}

struct Pretended(Apple);

impl Device for Pretended {
    fn open(&self, hear: Hear) -> Answer<Box<dyn Players>, Trouble> {
        self.0.open(hear)
    }

    fn press(&self, key: Key) -> Result<()> {
        self.0.press(key)
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        Ok(Vec::new())
    }

    fn programs(&self) -> Result<Vec<Program>> {
        Ok(Vec::new())
    }
}

fn media(tools: &Arc<Pretend>) -> Media {
    let tools: Arc<dyn Tools> = Arc::<Pretend>::clone(tools);
    let mut pace = quick();
    pace.linger = Duration::from_secs(2);
    Media::with_pace(Arc::new(Pretended(Apple::new(tools))), pace)
}

fn apps(sessions: &Sessions) -> Vec<&str> {
    sessions
        .sessions
        .iter()
        .map(|one| one.app.as_str())
        .collect()
}

#[test]
fn the_adapter_is_listened_to_controlled_and_stopped() {
    let dir = app_system_base::test_dir::TestDir::new("media-stream");
    let tools = Pretend::new(&dir);
    tools.write("stream", &format!("{SONG}\n"));
    tools.write("answer", "");
    let media = media(&tools);
    let ear = Ear::on(&media);
    let first = ear.wait(1)[0].clone();
    assert_eq!(apps(&first), ["com.example.tunes"]);
    let id = first.sessions[0].id.clone();
    media.act(&id, Act::PlayPause).expect("done");
    media.act(&id, Act::Seek(1_500)).expect("done");
    media.act(&id, Act::Shuffle(true)).expect("done");
    media.act(&id, Act::Repeat(Repeat::Off)).expect("done");
    media.press(Key::Next).expect("done");
    assert_eq!(
        tools.asked(),
        ["send 2", "seek 1500000", "shuffle 3", "repeat 1", "send 4"]
    );
    assert_eq!(media.picture(&id), Ok(Some(vec![1, 2, 3])));
    ear.leave();
    until("the adapter is stopped", || !media.is_working());
    assert_eq!(tools.streams.load(Ordering::SeqCst), 1);
}

#[test]
fn an_adapter_that_keeps_failing_is_given_up_for_scripts() {
    let dir = app_system_base::test_dir::TestDir::new("media-scripts");
    let tools = Pretend::new(&dir);
    tools.write("music", "paused\tMade up\tSomeone\tRecord\t200\t3\n");
    tools.write("spotify", "playing\tAnother\tSomeone\tRecord\t200000\t3\n");
    tools.write("answer", "");
    let media = media(&tools);
    let ear = Ear::on(&media);
    let both = ["com.apple.Music", "com.spotify.client"];
    until("both players are named", || ear.all().last().is_some_and(|last| apps(last) == both));
    let all = ear.all();
    assert!(all.iter().all(|state| state.known || state.sessions.is_empty()));
    let last = all.last().expect("a state");
    assert!(last.known && !last.sessions[0].current && last.sessions[1].current);
    assert_eq!(tools.streams.load(Ordering::SeqCst), 3);
    media.act("com.apple.Music", Act::Next).expect("done");
    let refused = media.act("com.apple.Music", Act::Shuffle(true));
    assert_eq!(
        refused.map_err(|error| error.code),
        Err(app_system_base::Code::Unsupported)
    );
    media.press(Key::PlayPause).expect("done");
    assert_eq!(
        tools.asked(),
        [
            "tell application \"Music\" to next track",
            "tell application \"Spotify\" to playpause"
        ]
    );
}

#[test]
fn a_key_is_pressed_only_when_the_player_is_known() {
    let dir = app_system_base::test_dir::TestDir::new("media-press");
    let tools = Pretend::new(&dir);
    let media = media(&tools);
    tools.write("answer", "null\n");
    let nobody = media.press(Key::PlayPause).map_err(|error| error.code);
    assert_eq!(nobody, Err(app_system_base::Code::Unsupported));
    tools.write("answer", r#"{"title":"Made up"}"#);
    let unnamed = media.press(Key::PlayPause).map_err(|error| error.code);
    assert_eq!(unnamed, Err(app_system_base::Code::Unsupported));
    tools.write("answer", r#"{"title":"Made up","bundleIdentifier":"a.b"}"#);
    media.press(Key::PlayPause).expect("done");
    assert_eq!(tools.asked(), ["get", "get", "get", "send 2"]);
}

#[test]
fn a_program_that_hangs_is_stopped() {
    let wait = if cfg!(windows) {
        let mut command = Command::new("ping");
        command.args(["-n", "30", "127.0.0.1"]);
        command
    } else {
        let mut command = Command::new("/bin/sleep");
        command.arg("30");
        command
    };
    let started = Instant::now();
    assert!(child::run(wait, Duration::from_millis(100)).is_err());
    assert!(started.elapsed() < Duration::from_secs(25));
    assert!(child::run(shell("exit 3"), Duration::from_secs(10)).is_err());
    let said = child::run(shell("echo hello"), Duration::from_secs(10));
    assert_eq!(said.as_deref().map(str::trim), Ok("hello"));
}

#[test]
fn a_paused_player_that_makes_sound_counts_as_playing_until_it_stops() {
    let dir = app_system_base::test_dir::TestDir::new("media-paused-sounding");
    let tools = Pretend::new(&dir);
    let paused = r#"{"type":"data","diff":false,"payload":{"bundleIdentifier":"com.soda.music","processIdentifier":321,"title":"Sunny","artist":"Jay","playing":false,"playbackRate":0,"durationMicros":200000000,"elapsedTimeMicros":10000000,"artworkData":"AQID"}}"#;
    tools.write("stream", &format!("{paused}\n"));
    tools.write("answer", "");
    *tools.sounding.lock().unwrap() = Some("com.soda.music".into());

    let tools_dyn: Arc<dyn Tools> = Arc::<Pretend>::clone(&tools);
    let mut pace = quick();
    pace.check = Duration::from_millis(40);
    pace.linger = Duration::from_secs(2);
    let player = Media::with_pace(Arc::new(Pretended(Apple::new(tools_dyn))), pace);
    let ear = Ear::on(&player);
    let first = ear.wait(1)[0].clone();
    assert_eq!(first.sessions[0].app, "com.soda.music");
    assert_eq!(first.sessions[0].track.title, "Sunny");
    assert_eq!(first.sessions[0].playback, Playback::Playing);
    assert!(first.sessions[0].artwork);
    assert!(first.sessions[0].can.play_pause);

    *tools.sounding.lock().unwrap() = Some("com.other.app".into());
    let second = ear.wait(2)[1].clone();
    assert_eq!(second.sessions[0].playback, Playback::Paused);
    ear.leave();
    until("the adapter is stopped", || !player.is_working());

    let dir2 = app_system_base::test_dir::TestDir::new("media-playing-skips-check");
    let tools2 = Pretend::new(&dir2);
    tools2.write("stream", &format!("{SONG}\n"));
    let media2 = media(&tools2);
    let ear2 = Ear::on(&media2);
    assert_eq!(ear2.wait(1)[0].sessions[0].playback, Playback::Playing);
    assert_eq!(tools2.sounding_checks.load(Ordering::SeqCst), 0);
    ear2.leave();
    until("the second adapter is stopped", || !media2.is_working());
}

#[test]
fn automation_denial_reports_os_permission_and_keeps_an_allowed_player() {
    let dir = app_system_base::test_dir::TestDir::new("media-automation-deny");
    let tools = Pretend::new(&dir);
    tools.write("music", "playing\tMade up\tSomeone\tRecord\t200\t3\n");
    tools.write("spotify.deny", "");
    tools.write("answer.deny", "");
    let mut scripts = Scripts::new(Arc::<Pretend>::clone(&tools));
    let found = scripts.list().expect("music still works");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].app, "com.apple.Music");
    let denied = scripts.act(found[0].key, Act::PlayPause).unwrap_err();
    match denied {
        Trouble::Refused(error) => {
            assert_eq!(error.code, app_system_base::Code::OsPermission);
            assert_eq!(error.permission.as_deref(), Some("automation"));
        }
        Trouble::Lost(message) => panic!("expected os-permission, got lost: {message}"),
    }

    tools.write("music.deny", "");
    assert!(matches!(scripts.list(), Err(Trouble::Lost(_))));
}

#[cfg(target_os = "macos")]
#[test]
fn the_stream_wrapper_stops_its_child_even_when_it_ignores_term() {
    use std::{
        io::{BufRead, BufReader},
        os::unix::process::CommandExt,
        process::Stdio,
    };

    let alive = |pid: &str| {
        Command::new("/bin/kill")
            .args(["-0", pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };

    for script in [
        "echo $$; exec /bin/sleep 30",
        "trap '' TERM; echo $$; while true; do /bin/sleep 1; done",
    ] {
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                END_WITH_US,
                "fuyu-media-adapter",
                "/bin/sh",
                "-c",
                script,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = command.spawn().expect("spawn wrapper");
        let stdout = child.stdout.take().expect("stdout");
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .expect("read pid");
        let pid = line.trim().to_owned();
        assert!(!pid.is_empty() && alive(&pid), "child should be alive: {pid}");

        drop(child.stdin.take());
        child::finish(&mut child, Duration::from_millis(200));
        assert!(!alive(&pid), "child {pid} survived cleanup for `{script}`");
    }
}

#[test]
fn dropping_a_replaced_adapter_does_not_wipe_the_new_adapters_state() {
    let dir = app_system_base::test_dir::TestDir::new("media-replaced-adapter");
    let tools = Pretend::new(&dir);
    tools.write("stream", &format!("{SONG}\n"));
    tools.write("answer", "");
    let apple = Apple::new(Arc::<Pretend>::clone(&tools));

    let mut first = apple.open(Arc::new(|_| {})).expect("first adapter");
    assert_eq!(first.list().expect("first list").len(), 1);
    let mut second = apple.open(Arc::new(|_| {})).expect("second adapter");
    assert_eq!(second.list().expect("second list").len(), 1);

    drop(first);
    let remaining = second.list().expect("second list after first dropped");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].app, "com.example.tunes");
    apple.press(Key::PlayPause).expect("press uses surviving adapter");
    assert_eq!(tools.asked(), ["send 2"]);
    drop(second);
}
