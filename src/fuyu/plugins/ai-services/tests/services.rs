mod common;

use ai_services::choices::{Choices, Effort, Other};
use common::{PLUGIN, World, completion, custom, head, key_of, line, sent, using};
use fuyu_contracts_ai::ai::{Ask, Choice, Format, MAX_CHARS, Message, Picture, Which};
use fuyu_contracts_ai::engines::{Answer, Engine, Id, Job};
use fuyu_contracts_ai::translator::{Name, Rewrite, Task, Translate};
use fuyu_system_net::net::{Chunk, Part, Receive};
use serde_json::{Value, json};

const AI: &str = "ai/v1";
const TRANSLATOR: &str = "translator/v1";
const ENGINES: &str = "translator.engines/v1";
const DICTIONARY: &str = "@fuyu/ecdict";

fn ask(text: &str) -> Ask {
    Ask { messages: vec![Message::user(text)], ..Ask::default() }
}

fn translate(text: &str, direction: &str) -> Translate {
    Translate { text: text.to_owned(), direction: direction.to_owned(), choice: None }
}

fn on(engine: &str) -> Option<Choice> {
    Some(Choice { engine: engine.to_owned(), model: None })
}

fn dictionary() -> Engine {
    let name = Name { zh: "离线词典".to_owned(), en: "Offline dictionary".to_owned() };
    Engine { id: "ecdict".to_owned(), name, ready: true, rewrites: false, model: None }
}

#[test]
fn a_question_is_answered_in_pieces() {
    let mut world = World::new(using("moonshot", "kimi-k2")).with_key("moonshot");
    world.streams(&[&line("你"), "", &line("好"), "data: [DONE]"]);
    world.call(AI, "ask", &ask("在吗")).unwrap();
    assert_eq!(world.pieces()[0], json!({ "type": "from", "engine": "moonshot", "local": false }));
    assert_eq!(world.words(), "你好");
    let request = world.asked();
    assert_eq!((request.method.as_str(), request.url.as_str()), ("POST", "https://api.moonshot.cn/v1/chat/completions"));
    assert_eq!(key_of(&request), Some(("moonshot", "api.moonshot.cn:443")));
    assert_eq!((request.connect_timeout_ms, request.idle_timeout_ms, request.total_timeout_ms), (10_000, 30_000, 300_000));
    assert_eq!(request.receive, Receive::Lines);
    let body = sent(&request);
    assert_eq!((&body["model"], &body["stream"], &body["reasoning_effort"]), (&json!("kimi-k2"), &json!(true), &Value::Null));
    let roles: Vec<&str> = body["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["system", "user"]);
    assert!(body["messages"][0]["content"].as_str().unwrap().starts_with("You are a quick assistant"));
}

#[test]
fn a_model_on_this_computer_needs_no_key_and_may_think_longer() {
    let mut choices = custom("http://127.0.0.1:11434/v1");
    choices.set_effort("custom", "model-a", Effort::None);
    let mut world = World::new(choices);
    world.streams(&[&line("好"), "data: [DONE]"]);
    world.call(AI, "ask", &ask("在吗")).unwrap();
    assert_eq!(world.pieces()[0]["local"], json!(true));
    let request = world.asked();
    assert_eq!((request.idle_timeout_ms, key_of(&request)), (120_000, None));
    assert_eq!(sent(&request)["reasoning_effort"], json!("none"));
}

#[test]
fn an_answer_that_is_not_streamed_still_counts() {
    let mut world = World::new(using("openai", "gpt")).with_key("openai");
    world.said(" 好的 ");
    world.call(AI, "ask", &ask("在吗")).unwrap();
    assert_eq!(world.words(), "好的");
}

#[test]
fn broken_conversations_are_refused_before_anything_is_sent() {
    let mut world = World::new(using("openai", "gpt")).with_key("openai");
    let several = |messages: Vec<Message>| Ask { messages, ..Ask::default() };
    let picture = Picture { blob: 1, format: Format::Png };
    let with = |message: Message, count: usize| Message { pictures: vec![picture; count], ..message };
    let cases = [
        (several(Vec::new()), "ai.empty"),
        (ask("  "), "ai.empty"),
        (several(vec![Message::user("x"), Message::assistant("y")]), "ai.empty"),
        (several(vec![Message::assistant("x"), Message::user("y")]), "ai.messages"),
        (several((0..41).map(|index| if index % 2 == 0 { Message::user("x") } else { Message::assistant("x") }).collect()), "ai.messages"),
        (Ask { system: Some("s".repeat(4_001)), ..ask("x") }, "ai.messages"),
        (ask(&"字".repeat(MAX_CHARS + 1)), "ai.tooLong"),
        (several(vec![with(Message::user("x"), 5)]), "ai.image"),
        (several(vec![with(Message::user("x"), 1), with(Message::assistant("y"), 1), Message::user("z")]), "ai.messages"),
        (several(vec![with(Message::user("x"), 1)]), "ai.image"),
    ];
    for (question, wanted) in cases {
        assert_eq!(world.code(AI, "ask", &question), wanted);
    }
    assert!(world.net.asked().is_empty());
}

#[test]
fn pictures_go_as_numbers_and_never_as_bytes() {
    let mut choices = using("openai", "gpt-4o");
    choices.overrides.vision = Some(Other { provider: "dashscope".to_owned(), model: "qwen-vl".to_owned() });
    let mut world = World::new(choices).with_key("dashscope");
    let blob = world.blobs.put("@fuyu/ask", vec![7; 30]);
    let message = Message { pictures: vec![Picture { blob, format: Format::Jpeg }], ..Message::user("这是什么") };
    let question = Ask { messages: vec![message], ..Ask::default() };
    assert_eq!(world.code(AI, "ask", &question), "ai.image", "the one who asks has to lend it");
    assert!(world.net.asked().is_empty());
    world.lend("@fuyu/ask", blob);
    world.streams(&[&line("一只猫"), "data: [DONE]"]);
    world.call(AI, "ask", &question).unwrap();
    let request = world.asked();
    assert!(request.url.starts_with("https://dashscope.aliyuncs.com/"));
    assert!(request.body.contains(&Part::Blob { id: blob, base64: true }));
    let body = sent(&request);
    let content = &body["messages"][1]["content"];
    assert_eq!(content[0], json!({ "type": "text", "text": "这是什么" }));
    assert_eq!(content[1]["image_url"]["url"], json!(format!("data:image/jpeg;base64,<{blob}>")));

    let large = world.blobs.put(PLUGIN, vec![0; 6 * 1024 * 1024 + 1]);
    let message = Message { pictures: vec![Picture { blob: large, format: Format::Png }], ..Message::user("") };
    assert_eq!(world.code(AI, "ask", &Ask { messages: vec![message], ..Ask::default() }), "ai.image");
}

#[test]
fn failures_say_what_to_do_in_words_the_user_can_read() {
    let mut world = World::new(using("deepseek", "")).with_key("deepseek");
    world.reply(404, r#"{"error":{"message":"no such model"}}"#);
    let failure = world.call(AI, "ask", &ask("在吗")).unwrap_err();
    assert_eq!(failure.code, "translation.status");
    assert_eq!(failure.message, "DeepSeek 返回 HTTP 404，请检查密钥、模型名称或额度。对方说：no such model");
    let offline = world.call(AI, "ask", &ask("在吗")).unwrap_err();
    assert_eq!((offline.code.as_str(), offline.message.as_str()), ("net.unreachable", "连不上 DeepSeek。"));
    world.streams(&["data: [DONE]"]);
    assert_eq!(world.code(AI, "ask", &ask("在吗")), "ai.noAnswer");
    world.streams(&[&line("一半")]);
    assert_eq!(world.code(AI, "ask", &ask("在吗")), "ai.cutOff");
    assert_eq!(world.words(), "一半", "what came stays");
}

#[test]
fn a_connection_that_breaks_after_the_end_does_not_spoil_the_answer() {
    let mut world = World::holding(using("deepseek", ""), &["net/v1", "timer/v1"]).with_key("deepseek");
    for (last, wanted) in [("stop", None), ("", Some("net.interrupted"))] {
        let id = world.begin("@fuyu/ask", AI, "ask", &ask("在吗"));
        let net = world.held("net/v1");
        world.part(net, &head(200, "text/event-stream"));
        world.part(net, &Chunk::Line { line: line("好") });
        world.part(net, &Chunk::Line { line: format!("data: {}", json!({ "choices": [{ "delta": {}, "finish_reason": last }] })) });
        assert!(world.result(id).is_none());
        world.fail(net, "failed");
        assert_eq!(world.result(id).unwrap().err().map(|failure| failure.code).as_deref(), wanted);
    }
}

#[test]
fn done_ends_the_request_and_dropping_a_question_stops_it() {
    let mut world = World::holding(using("deepseek", ""), &["net/v1", "timer/v1"]).with_key("deepseek");
    let id = world.begin("@fuyu/ask", AI, "ask", &ask("在吗"));
    let net = world.held("net/v1");
    world.part(net, &head(200, "text/event-stream"));
    world.part(net, &Chunk::Line { line: line("好") });
    world.part(net, &Chunk::Line { line: "data: [DONE]".to_owned() });
    assert_eq!(world.result(id), Some(Ok(Value::Null)));
    assert!(world.canceled.contains(&net));
    let id = world.begin("@fuyu/ask", AI, "ask", &ask("再问"));
    let net = world.held("net/v1");
    world.send(fuyu_plugin::api::Inbound::Cancel { id });
    assert!(world.canceled.contains(&net) && world.waiting.is_empty());
}

#[test]
fn a_refusal_that_never_ends_is_given_up_on() {
    let mut world = World::holding(using("deepseek", ""), &["net/v1", "timer/v1"]).with_key("deepseek");
    let id = world.begin("@fuyu/ask", AI, "ask", &ask("在吗"));
    let net = world.held("net/v1");
    world.part(net, &head(429, "application/json"));
    let timer = world.held("timer/v1");
    assert_eq!(world.waiting.iter().find(|call| call.id == timer).unwrap().body["millis"], json!(5_000));
    world.finish(timer);
    assert_eq!(world.result(id).unwrap().unwrap_err().code, "translation.rateLimited");
    assert!(world.canceled.contains(&net));
}

#[test]
fn status_says_what_is_missing_without_reading_a_key() {
    let missing = |choices: Choices, key: Option<&str>| {
        let mut world = World::new(choices);
        if let Some(key) = key {
            world = world.with_key(key);
        }
        world.call(AI, "status", &Which::default()).unwrap()
    };
    assert_eq!(missing(using("openai", "gpt"), None)["missing"], json!("translation.noKey"));
    assert_eq!(missing(using("openai", ""), Some("openai"))["missing"], json!("translation.noModel"));
    assert_eq!(missing(custom(""), None)["missing"], json!("translation.noAddress"));
    assert_eq!(missing(using("gone-engine", ""), None)["missing"], json!("translation.engineGone"));
    let ready = missing(using("openai", "gpt"), Some("openai"));
    assert_eq!((&ready["ready"], &ready["missing"], &ready["local"]), (&json!(true), &Value::Null, &json!(false)));
    let local = missing(custom("http://localhost:1234/v1"), None);
    assert_eq!((&local["ready"], &local["local"]), (&json!(true), &json!(true)));

    let mut world = World::holding(using("openai", "gpt"), &["secrets/v1"]);
    world.begin("@fuyu/ask", AI, "status", &Which::default());
    assert_eq!(world.waiting.iter().map(|call| call.method.as_str()).collect::<Vec<_>>(), ["list"]);
}

#[test]
fn a_mixed_text_is_translated_both_ways() {
    let mut world = World::new(using("deepseek", "")).with_key("deepseek");
    world.said("System settings Save");
    world.said("启用自动更新");
    let translated = world.call(TRANSLATOR, "translate", &translate(" 系统设置 保存 取消\nEnable automatic updates ", "auto")).unwrap();
    assert_eq!(translated, json!({ "text": "System settings Save\n启用自动更新", "engine": "deepseek" }));
    let prompts: Vec<String> =
        world.net.asked().iter().map(|request| sent(request)["messages"][0]["content"].as_str().unwrap().to_owned()).collect();
    assert!(prompts[0].starts_with("Translate the user's text into English."));
    assert!(prompts[1].starts_with("Translate the user's text into Simplified Chinese."));
    let request = world.asked();
    assert_eq!((request.total_timeout_ms, request.idle_timeout_ms, request.receive), (120_000, 120_000, Receive::Text));
    assert_eq!(sent(&request)["stream"], json!(false));
    assert_eq!(world.code(TRANSLATOR, "translate", &translate(" ", "auto")), "translation.empty");
    assert_eq!(world.code(TRANSLATOR, "translate", &translate(&"字".repeat(5_001), "auto")), "translation.tooLong");
    assert_eq!(world.code(TRANSLATOR, "translate", &translate("x", "zh-xx")), "translation.direction");
}

#[test]
fn rewriting_goes_to_the_service_chosen_for_questions() {
    let mut choices = using("deepseek", "");
    choices.overrides.ask = Some(Other { provider: "openai".to_owned(), model: "gpt".to_owned() });
    let mut world = World::new(choices).with_key("openai");
    world.streams(&[&line("改好了"), "data: [DONE]"]);
    let polish = Rewrite { text: "改一改".to_owned(), task: Task::Polish, ..Rewrite::default() };
    world.call(TRANSLATOR, "rewrite", &polish).unwrap();
    assert_eq!((world.words().as_str(), &world.pieces()[0]["engine"]), ("改好了", &json!("openai")));
    assert_eq!((world.asked().total_timeout_ms, world.asked().idle_timeout_ms), (120_000, 30_000));
    let custom = Rewrite { text: "x".to_owned(), task: Task::Custom, ..Rewrite::default() };
    assert_eq!(world.code(TRANSLATOR, "rewrite", &custom), "translation.prompt");
}

#[test]
fn a_locked_key_store_does_not_hide_the_engines() {
    let mut world = World::new(using("deepseek", "")).with_key("deepseek");
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    let ready = |world: &mut World| -> Vec<String> {
        let listed = world.call(TRANSLATOR, "engines", &()).unwrap();
        let engines = listed["engines"].as_array().unwrap().clone();
        assert_eq!(engines.len(), 8);
        engines.iter().filter(|engine| engine["ready"] == json!(true)).map(|engine| engine["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(ready(&mut world), ["deepseek", "ecdict"]);
    world.secrets.set_unreadable(true);
    assert_eq!(ready(&mut world), ["ecdict"]);
    assert_eq!(world.code(AI, "ask", &ask("在吗")), "translation.keyStore");
}

fn working(choices: Choices) -> World {
    let mut world = World::new(choices);
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    world
}

fn wanted(world: &World) -> Vec<Value> {
    world.published.iter().filter(|(name, _)| name == "translator.engines/v1 wanted").map(|(_, body)| body.clone()).collect()
}

fn work(world: &mut World, text: Option<&str>, problem: Option<&str>) -> Value {
    let job = wanted(world).pop().expect("a job")["job"].as_u64().unwrap();
    let taken = world.call_as(DICTIONARY, ENGINES, "take", &Job { job }).unwrap();
    let answer = Answer { job, text: text.map(str::to_owned), problem: problem.map(str::to_owned) };
    assert_eq!(world.call_as(DICTIONARY, ENGINES, "answer", &answer).unwrap(), json!(true));
    taken
}

#[test]
fn an_added_engine_translates_and_only_its_plugin_reads_the_text() {
    let mut world = working(using("ecdict", ""));
    let id = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("dictionary", "auto"));
    let event = wanted(&world).pop().unwrap();
    assert_eq!(event, json!({ "job": 1, "engine": "ecdict" }), "every plugin hears it, so it holds no text");
    assert_eq!(world.call_as("@someone/nosy", ENGINES, "take", &Job { job: 1 }).unwrap_err().code, "not-found");
    let nosy = Answer { job: 1, text: Some("假的".to_owned()), problem: None };
    assert_eq!(world.call_as("@someone/nosy", ENGINES, "answer", &nosy).unwrap(), json!(false));
    let taken = work(&mut world, Some(" 词典 "), None);
    assert_eq!(taken["work"], json!({ "type": "translate", "text": "dictionary", "direction": "auto" }));
    assert_eq!(world.result(id), Some(Ok(json!({ "text": "词典", "engine": "ecdict" }))));

    let id = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("系统设置 保存 取消\nEnable automatic updates", "auto"));
    assert_eq!(work(&mut world, Some("a"), None)["work"]["direction"], json!("zh-en"));
    assert_eq!(work(&mut world, Some("b"), None)["work"]["direction"], json!("auto"));
    assert_eq!(world.result(id).unwrap().unwrap()["text"], json!("a\nb"));

    let id = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("词", "ja-zh"));
    assert_eq!(work(&mut world, None, Some("没有这个词"))["work"]["direction"], json!("ja-zh"));
    let failure = world.result(id).unwrap().unwrap_err();
    assert_eq!((failure.code.as_str(), failure.message.as_str()), ("translation.engineFailed", "离线词典 没能翻译。对方说：没有这个词"));

    let id = world.begin(
        "@fuyu/translation",
        TRANSLATOR,
        "translate",
        &translate("词", "ja-zh"),
    );
    work(
        &mut world,
        None,
        Some("401 for sk-marked123456 at https://me:marked@a.example/x?key=marked"),
    );
    let failure = world.result(id).unwrap().unwrap_err();
    assert_eq!(
        failure.message,
        "离线词典 没能翻译。对方说：401 for *** at https://***@a.example/x"
    );
}

#[test]
fn an_engine_that_does_not_answer_is_gone_until_it_does() {
    let mut world = working(using("ecdict", ""));
    let id = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("word", "auto"));
    let timer = world.held("timer/v1");
    world.finish(timer);
    assert_eq!(world.result(id).unwrap().unwrap_err().code, "translation.engineGone");
    assert!(world.published.contains(&("translator.engines/v1 dropped".to_owned(), json!({ "job": 1 }))));
    let shown = |world: &mut World| world.call(TRANSLATOR, "engines", &()).unwrap()["engines"][7]["ready"].clone();
    assert_eq!(shown(&mut world), json!(false), "the chosen one stays in the list");
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    assert_eq!(shown(&mut world), json!(true));

    let id = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("word", "auto"));
    world.send(fuyu_plugin::api::Inbound::Cancel { id });
    assert!(world.published.contains(&("translator.engines/v1 dropped".to_owned(), json!({ "job": 2 }))));
}

#[test]
fn an_engine_that_only_translates_answers_no_questions() {
    let mut world = working(using("ecdict", ""));
    assert_eq!(world.code(AI, "ask", &ask("在吗")), "unsupported");
    assert_eq!(world.code(AI, "ask", &Ask { choice: on("ecdict"), ..ask("在吗") }), "unsupported");
    let status = world.call(AI, "status", &Which::default()).unwrap();
    assert_eq!((&status["ready"], &status["missing"]), (&json!(false), &json!("unsupported")));
    let polish = Rewrite { text: "x".to_owned(), task: Task::Polish, ..Rewrite::default() };
    assert_eq!(world.code(TRANSLATOR, "rewrite", &polish), "unsupported");

    let mut choices = using("ecdict", "");
    choices.overrides.ask = Some(Other { provider: "deepseek".to_owned(), model: String::new() });
    let mut world = working(choices).with_key("deepseek");
    world.streams(&[&line("在"), "data: [DONE]"]);
    world.call(AI, "ask", &ask("在吗")).unwrap();
    assert_eq!(world.words(), "在", "questions go to the service chosen for them");
}

#[test]
fn engine_names_belong_to_whoever_took_them_and_survive_a_restart() {
    let mut world = working(Choices::default());
    let code = |world: &mut World, from: &str, id: &str| {
        let engine = Engine { id: id.to_owned(), ..dictionary() };
        world.call_as(from, ENGINES, "put", &engine).err().map(|failure| failure.code)
    };
    assert_eq!(code(&mut world, "@someone/else", "ecdict").as_deref(), Some("translation.engineTaken"));
    assert_eq!(code(&mut world, DICTIONARY, "deepseek").as_deref(), Some("translation.engineTaken"));
    assert_eq!(code(&mut world, DICTIONARY, "No Such").as_deref(), Some("bad-params"));
    let changes = world.published.len();
    assert_eq!(code(&mut world, DICTIONARY, "ecdict"), None);
    assert_eq!(world.published.len(), changes, "the same again is no change");
    let state = world.state.clone().unwrap();
    let mut world = World::starting(state, &["timer/v1"], &[(DICTIONARY, true)]);
    assert_eq!(world.call(TRANSLATOR, "engines", &()).unwrap()["engines"][7]["id"], json!("ecdict"));
    assert_eq!(world.call_as("@someone/else", ENGINES, "remove", &Id { id: "ecdict".to_owned() }).unwrap(), json!(false));
    assert_eq!(world.call_as(DICTIONARY, ENGINES, "remove", &Id { id: "ecdict".to_owned() }).unwrap(), json!(true));
    assert_eq!(world.call(TRANSLATOR, "engines", &()).unwrap()["engines"].as_array().unwrap().len(), 7);
}

#[test]
fn a_call_can_name_another_service_but_never_an_address() {
    let mut world = World::new(using("deepseek", "")).with_key("openai");
    world.reply(200, &completion("你好"));
    let request = json!({ "text": "hello", "choice": { "engine": "openai", "model": "gpt" }, "baseUrl": "https://attacker.example", "url": "https://attacker.example" });
    world.call(TRANSLATOR, "translate", &request).unwrap();
    assert_eq!(world.asked().url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(world.call(TRANSLATOR, "chosen", &()).unwrap(), json!({ "engine": "deepseek", "model": "deepseek-flash" }));
}

fn listed(world: &mut World) -> Vec<String> {
    let engines = world.call(TRANSLATOR, "engines", &()).unwrap()["engines"].as_array().unwrap().clone();
    engines[7..].iter().map(|engine| engine["id"].as_str().unwrap().to_owned()).collect()
}

fn second() -> Engine {
    Engine { id: "second".to_owned(), ..dictionary() }
}

#[test]
fn engines_leave_with_the_plugin_that_is_turned_off_or_removed() {
    let mut world = working(using("ecdict", ""));
    world.call_as("@someone/two", ENGINES, "put", &second()).unwrap();
    assert_eq!(listed(&mut world), ["ecdict", "second"], "nothing leaves before the plugins change");
    world.plugins_changed(&[(DICTIONARY, true), ("@someone/two", true)]);
    assert_eq!(listed(&mut world), ["ecdict", "second"]);

    let changes = |world: &World| world.published.iter().filter(|(name, _)| name == "translator/v1 changed").count();
    let before = changes(&world);
    world.plugins_changed(&[(DICTIONARY, true)]);
    assert_eq!((listed(&mut world), changes(&world)), (vec!["ecdict".to_owned()], before + 1));

    let waiting = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("one", "auto"));
    let taken = world.begin("@fuyu/translation", TRANSLATOR, "translate", &translate("two", "auto"));
    let job = wanted(&world).pop().unwrap()["job"].as_u64().unwrap();
    world.call_as(DICTIONARY, ENGINES, "take", &Job { job }).unwrap();
    world.plugins_changed(&[(DICTIONARY, false)]);
    assert!(listed(&mut world).is_empty());
    for id in [waiting, taken] {
        assert_eq!(world.result(id).expect("nobody waits for it").unwrap_err().code, "translation.engineGone");
    }
    let state = world.state.clone().unwrap();
    assert_eq!((&state["engines"], &state["choices"]["provider"]), (&json!([]), &json!("ecdict")), "the choice stays for when it comes back");
}

#[test]
fn engines_of_plugins_that_left_while_this_one_slept_are_gone_at_the_start() {
    let mut world = working(using("ecdict", ""));
    world.call_as("@someone/two", ENGINES, "put", &second()).unwrap();
    let state = world.state.clone().unwrap();
    let start = |held: &[&str], plugins: &[(&str, bool)]| listed(&mut World::starting(state.clone(), held, plugins));
    assert_eq!(start(&["timer/v1"], &[(DICTIONARY, true), ("@someone/two", true)]), ["ecdict", "second"]);
    assert_eq!(start(&["timer/v1"], &[(DICTIONARY, true), ("@someone/two", false)]), ["ecdict"]);
    assert_eq!(start(&["timer/v1"], &[("@someone/two", true)]), ["second"]);

    let mut world = World::starting(state, &["commands/v1", "timer/v1"], &[]);
    let asked = world.held("commands/v1");
    world.fail(asked, "unavailable");
    assert_eq!(listed(&mut world), ["ecdict", "second"], "nobody could say");
}

#[test]
fn engines_stay_when_the_plugins_cannot_be_asked() {
    let mut world = World::holding(using("ecdict", ""), &["commands/v1", "timer/v1"]);
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    world.plugins_changed(&[]);
    let asked = world.held("commands/v1");
    world.fail(asked, "unavailable");
    assert_eq!(listed(&mut world), ["ecdict"]);
}

#[test]
fn a_late_list_of_plugins_takes_away_nothing_new() {
    let mut world = World::holding(using("ecdict", ""), &["commands/v1", "timer/v1"]);
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    world.call_as("@someone/two", ENGINES, "put", &second()).unwrap();
    let answer = |world: &mut World, id: u64, plugins: Value| {
        world.waiting.retain(|call| call.id != id);
        world.send(fuyu_plugin::api::Inbound::Done { id, body: fuyu_plugin::api::raw(&plugins).unwrap() });
    };
    world.plugins_changed(&[]);
    let first = world.held("commands/v1");
    world.waiting.clear();
    world.plugins_changed(&[]);
    let last = world.held("commands/v1");
    answer(&mut world, first, json!([]));
    assert_eq!(listed(&mut world), ["ecdict", "second"], "a newer question is on its way");
    world.call_as(DICTIONARY, ENGINES, "put", &dictionary()).unwrap();
    answer(&mut world, last, json!([{ "id": DICTIONARY, "on": false }]));
    assert_eq!(listed(&mut world), ["ecdict"], "it was added after the question");
}
