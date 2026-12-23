use std::{
    borrow::Cow,
    env, fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use tauri::{
    utils::assets::{AssetKey, AssetsIter, CspHash},
    AppHandle, Assets, Manager, WebviewUrl, WebviewWindowBuilder, Wry,
};

use super::WINDOW_LABEL;

const TEST: &str = "translation::window_tests::opening_the_window_from_a_page_does_not_freeze_the_app";
const CHILD: &str = "FUYU_TRANSLATION_WINDOW_TEST";
const OPENER: &str = "opener";
const PAGE_READY: &str = "the page is ready";
const DONE: &str = "the translation window opened";
const LIMIT: Duration = Duration::from_secs(60);
const CLEAN_UP: Duration = Duration::from_secs(10);
const WAIT: Duration = Duration::from_millis(20);
const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><script>
if (location.search === "?opener") {
  const { invoke } = window.__TAURI_INTERNALS__;
  const present = () => invoke("present_translation_window");
  const toggle = () => invoke("toggle_translation_window");
  const check = (step, visible) => invoke("expect_window", { step, visible });
  (async () => {
    await invoke("page_ready");
    await Promise.all([present(), present()]);
    await check("two clicks", true);
    await toggle();
    await check("toggled off", false);
    await invoke("lose_window");
    await toggle();
    await check("opened again", true);
    await invoke("finish", { problem: null });
  })().catch((error) => invoke("finish", { problem: String(error) }));
}
</script>"#;

struct Pages;

impl Assets<Wry> for Pages {
    fn get(&self, _: &AssetKey) -> Option<Cow<'_, [u8]>> {
        Some(Cow::Borrowed(PAGE.as_bytes()))
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }

    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

#[tauri::command]
fn page_ready() {
    println!("{PAGE_READY}");
}

#[tauri::command]
async fn expect_window(app: AppHandle, step: String, visible: bool) -> Result<(), String> {
    let window = app.get_webview_window(WINDOW_LABEL).ok_or_else(|| format!("{step}: there is no window"))?;
    let shown = window.is_visible().map_err(|error| format!("{step}: {error}"))?;
    (shown == visible).then_some(()).ok_or_else(|| format!("{step}: visible is {shown}"))
}

#[tauri::command]
async fn lose_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.destroy().map_err(|error| error.to_string())?;
    }
    while app.get_webview_window(WINDOW_LABEL).is_some() {
        thread::sleep(WAIT);
    }
    Ok(())
}

#[tauri::command]
async fn finish(app: AppHandle, problem: Option<String>) {
    match problem {
        None => println!("{DONE}"),
        Some(problem) => println!("{problem}"),
    }
    app.exit(0);
}

fn run_app(identifier: String) {
    let mut context = crate::context();
    context.set_assets(Box::new(Pages));
    let config = context.config_mut();
    config.identifier = identifier;
    config.build.dev_url = None;
    config.app.security.csp = None;
    config.app.security.dev_csp = None;
    config.app.windows.retain(|window| window.label == WINDOW_LABEL);
    assert_eq!(config.app.windows.len(), 1);
    assert!(!config.app.windows[0].create, "the translation window is created on demand");
    let ran = tauri::Builder::default()
        .any_thread()
        .invoke_handler(tauri::generate_handler![
            crate::translation::present_translation_window,
            crate::translation::toggle_translation_window,
            page_ready,
            expect_window,
            lose_window,
            finish,
        ])
        .setup(|app| {
            WebviewWindowBuilder::new(app, OPENER, WebviewUrl::App("index.html?opener".into())).inner_size(320.0, 200.0).focused(false).build()?;
            Ok(())
        })
        .run(context);
    if let Err(error) = ran {
        println!("{error}");
    }
}

fn remove_data(identifier: &str) {
    let Some(local) = env::var_os("LOCALAPPDATA") else { return };
    let dir = PathBuf::from(local).join(identifier);
    let started = Instant::now();
    while dir.exists() && started.elapsed() < CLEAN_UP {
        if fs::remove_dir_all(&dir).is_err() {
            thread::sleep(WAIT);
        }
    }
}

#[test]
fn opening_the_window_from_a_page_does_not_freeze_the_app() {
    if let Ok(identifier) = env::var(CHILD) {
        return run_app(identifier);
    }
    let identifier = format!("com.tixxin.fuyu.window-test-{}", std::process::id());
    let log = env::temp_dir().join(format!("{identifier}.log"));
    let mut child = Command::new(env::current_exe().expect("this test program"))
        .args([TEST, "--exact", "--nocapture"])
        .env(CHILD, &identifier)
        .stdout(fs::File::create(&log).expect("create the log"))
        .spawn()
        .expect("start the test app");
    let started = Instant::now();
    let in_time = loop {
        if child.try_wait().expect("look at the test app").is_some() {
            break true;
        }
        if started.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        thread::sleep(WAIT);
    };
    let said = fs::read_to_string(&log).expect("read what the test app said");
    let _ = fs::remove_file(&log);
    remove_data(&identifier);
    if !said.contains(PAGE_READY) {
        assert!(env::var_os("CI").is_none(), "the test page did not load: {said}");
        eprintln!("skipped: no web page can be shown here");
        return;
    }
    assert!(in_time, "the app froze after the page asked for the translation window: {said}");
    assert!(said.contains(DONE), "{said}");
}
