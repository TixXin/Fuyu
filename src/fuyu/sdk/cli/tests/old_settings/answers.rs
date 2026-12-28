use super::*;

const LATE: Duration = Duration::from_secs(21);
const ADDED: &str = "  fuyu plugin <new|check|build|pack|dev|docs|keygen|sign> ... Make a plugin for Fuyu (fuyu plugin --help)\n";

#[derive(Deserialize)]
struct Exchange {
    asked: String,
    #[serde(default)]
    sent: Value,
    replied: Value,
}

#[derive(Deserialize)]
struct Told {
    say: Value,
    #[serde(default)]
    fuyu: Vec<Exchange>,
    answer: Value,
}

#[derive(Deserialize)]
struct Ran {
    args: Vec<String>,
    settings: Option<String>,
    #[serde(default)]
    fuyu: Vec<Exchange>,
    code: i32,
    out: String,
    err: String,
}

impl Computer {
    fn expect(&self, fuyu: &[Exchange]) {
        self.island.asked.lock().unwrap().clear();
        self.island.script.lock().unwrap().extend(fuyu.iter().map(|one| one.replied.clone()));
    }

    fn check(&self, fuyu: Vec<Exchange>, what: &impl Display) {
        let mut asked = self.island.asked();
        for (_, sent) in &mut asked {
            if let Some(folder) = sent.get_mut("cwd") {
                assert!(Path::new(folder.as_str().unwrap()).ends_with(self.folder.file_name().unwrap()), "{folder}");
                *folder = json!("<folder>");
            }
            if let Some(call) = sent.get_mut("callId") {
                assert!(call.as_str().unwrap().starts_with("mcp-"), "{call}");
                *call = json!("<call>");
            }
        }
        let wanted: Vec<(String, Value)> = fuyu.into_iter().map(|one| (one.asked, one.sent)).collect();
        assert_eq!(asked, wanted, "{what}");
        assert!(self.island.script.lock().unwrap().is_empty(), "{what}");
    }
}

fn recorded(sample: &str) -> String {
    sample.replace("<version>", env!("CARGO_PKG_VERSION"))
}

fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
}

fn text(answer: &Value) -> &str {
    answer["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}"))
}

#[test]
fn every_tool_asks_and_answers_as_it_did_in_the_old_version() {
    let computer = Computer::new();
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    let calls: Vec<Told> = serde_json::from_str(&recorded(include_str!("../samples/old-tools.json"))).unwrap();
    for Told { say, fuyu, answer } in calls {
        computer.expect(&fuyu);
        match &say {
            Value::String(line) => agent.say(line),
            message => agent.say(message),
        }
        if !answer.is_null() {
            assert_eq!(agent.hear(), answer, "{say}");
        }
        computer.check(fuyu, &say);
    }
    assert_eq!(agent.leave(), (Some(0), Vec::new()));
}

#[test]
fn every_command_prints_and_ends_as_it_did_in_the_old_version() {
    let computer = Computer::new();
    let usual = std::fs::read_to_string(&computer.settings).unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let taken = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (port, nobody) = (computer.island.port.to_string(), taken.local_addr().unwrap().port().to_string());
    let runs: Vec<Ran> = serde_json::from_str(&recorded(include_str!("../samples/old-commands.json"))).unwrap();
    let [usage, of_activity] = [0, 1].map(|at| runs[at].out.trim_end().to_owned());
    let file = computer.settings.display().to_string();
    let words = |text: &str| {
        let text = text.replace("<usage>", &usage).replace("<activity usage>", &of_activity).replace("<file>", &file);
        text.replace("  fuyu --version\n", &format!("{ADDED}  fuyu --version\n"))
            .replace("Switch the local API on in Fuyu > Settings > Local API first.", "For health, activity and mcp, switch on Fuyu > Settings > Local API first.")
    };
    for Ran { args, settings, fuyu, code, out, err } in runs {
        match settings.as_deref() {
            Some("<none>") => std::fs::remove_file(&computer.settings).unwrap(),
            given => {
                let text = given.unwrap_or(&usual).replace("<port>", &port).replace("<nobody>", &nobody).replace("<token>", &computer.island.token);
                std::fs::write(&computer.settings, text).unwrap();
            }
        }
        computer.expect(&fuyu);
        let what = format!("{args:?} with {settings:?}");
        assert_eq!(computer.run(&args), (Some(code), words(&out), words(&err)), "{what}");
        computer.check(fuyu, &what);
    }
}

#[cfg(unix)]
fn half_a_character() -> std::ffi::OsString {
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(&"构建".as_bytes()[..4]).to_owned()
}

#[cfg(windows)]
fn half_a_character() -> std::ffi::OsString {
    use std::os::windows::ffi::OsStringExt;
    let half = "🚀".encode_utf16().next().unwrap();
    std::ffi::OsString::from_wide(&[half])
}

#[test]
fn an_argument_with_half_a_character_in_it_ends_the_command_before_it_asks_anything() {
    let computer = Computer::new();
    let cut = half_a_character();
    for words in [&["activity", "update", "build", "--body"][..], &["mcp"], &["health", "--config"], &[]] {
        let args: Vec<&OsStr> = words.iter().map(OsStr::new).chain([cut.as_os_str()]).collect();
        let (code, out, _) = computer.run(&args);
        assert_eq!((code, out.as_str()), (Some(101), ""), "{args:?}");
    }
    assert!(computer.island.asked().is_empty());
}

#[test]
fn an_agent_that_stays_open_finds_fuyu_again_after_every_start() {
    let computer = Computer::new();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let taken = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let nobody = taken.local_addr().unwrap().port();
    std::fs::write(&computer.settings, LOCAL_API.replace("<port>", &nobody.to_string())).unwrap();
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    let own: Value = serde_json::from_str(include_str!("../samples/mcp-tools.json")).unwrap();
    assert_eq!(agent.ask("tools/list", &json!({})), json!({ "tools": own }));
    let message = || call(1, "notify", json!({ "title": "x" }));
    agent.say(&message());
    let answer = agent.hear();
    assert!(text(&answer).starts_with(&format!("Could not reach Fuyu at 127.0.0.1:{nobody} (")) && text(&answer).ends_with("). Is Fuyu running?"), "{answer}");
    for island in [Island::open(), Island::open()] {
        keep(computer.settings.parent().unwrap(), &island, &island.token);
        agent.say(&message());
        assert_eq!(text(&agent.hear()), "Shown on the Fuyu island.");
        assert_eq!(island.asked().len(), 1);
    }
}

#[test]
fn an_agent_that_stays_open_follows_a_home_that_moves() {
    let computer = Computer::new();
    let (app_data, moved) = (computer.settings.parent().unwrap(), computer.folder.join("moved"));
    std::fs::remove_file(&computer.settings).unwrap();
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    let mut notify = || {
        agent.say(&call(1, "notify", json!({ "title": "x" })));
        text(&agent.hear()).to_owned()
    };
    let missing = format!("Fuyu's local API settings were not found at {}. ", computer.settings.display());
    assert!(notify().starts_with(&missing));
    for home in [moved.join("one"), moved.join("two"), app_data.to_owned()] {
        let island = Island::open();
        keep(&home, &island, &island.token);
        if home != app_data {
            std::fs::write(app_data.join("home.json"), json!({ "home": home }).to_string()).unwrap();
        }
        assert_eq!((notify().as_str(), island.asked().len()), ("Shown on the Fuyu island.", 1), "{}", home.display());
    }
}

#[test]
fn a_person_gets_time_to_answer_and_a_fuyu_that_hangs_does_not() {
    let computer = Computer::with(Island::answering(LATE));
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    agent.say(&call(1, "ask_user", json!({ "question": "发布吗？" })));
    agent.say(&call(2, "change_clipboard", json!({ "id": "c1", "action": "copy" })));
    agent.say(&call(3, "activity", json!({ "action": "wait", "id": "pressed" })));
    agent.say(&call(4, "fuyu_weather__forecast", json!({})));
    agent.say(&call(5, "notify", json!({ "title": "x" })));
    agent.say(&json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/list" }));
    let answers: Vec<Value> = std::iter::repeat_with(|| agent.hear()).take(6).collect();
    assert_eq!((&answers[0]["id"], answers[0]["result"]["tools"].as_array().unwrap().len()), (&json!(6), 10));
    assert_eq!((&answers[1]["id"], &answers[1]["result"]["isError"]), (&json!(5), &json!(true)));
    assert!(text(&answers[1]).starts_with("Fuyu did not answer properly ("), "{}", answers[1]);
    let mut late: Vec<(u64, &str)> = answers[2..].iter().map(|answer| (answer["id"].as_u64().unwrap(), text(answer))).collect();
    late.sort_unstable();
    let wanted = [(1, "The user answered yes."), (2, "Done: the user allowed it on the Fuyu island."), (3, "The user pressed the button \"go\"."), (4, "晴")];
    assert_eq!(late, wanted);
}

#[test]
fn a_long_answer_comes_whole_and_one_on_its_way_still_comes_when_the_agent_leaves() {
    let computer = Computer::new();
    let mut agent = computer.launch(CLAUDE_CODE, from_json);
    let todos = json!({ "todos": ["写周报".repeat(100_000)] });
    computer.island.script.lock().unwrap().push_back(json!({ "status": 200, "said": todos }));
    agent.say(&call(1, "list_todos", json!({})));
    let (code, lines) = agent.leave();
    let answers: Vec<Value> = lines.iter().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!((code, answers.len()), (Some(0), 1));
    assert_eq!(serde_json::from_str::<Value>(text(&answers[0])).unwrap(), todos);
}
