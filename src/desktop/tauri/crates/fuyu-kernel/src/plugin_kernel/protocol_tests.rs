use plugin_base::{Event, HostState};
use serde_json::json;

use super::{client_paths, observe, registered, serve, try_csp, Allowed, Listed, ProtocolResponse, CSP};

const OK: u16 = 200;
const NOT_FOUND: u16 = 404;
const METHOD_NOT_ALLOWED: u16 = 405;

fn get(root: Option<&std::path::Path>, allowed: &Allowed, path: &str, method: &str) -> ProtocolResponse {
    serve(root, allowed, method, path, None)
}

fn status(root: &std::path::Path, allowed: &Allowed, path: &str) -> u16 {
    get(Some(root), allowed, path, "GET").status
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-protocol-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["hello", "packages/@acme/clock/dist", "data/timer", "data/@acme/clock", "loose"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for (file, text) in [
        ("hello/island.js", "export default () => {};"),
        ("hello/style.css", "a{}"),
        ("hello/icon.svg", "<svg/>"),
        ("packages/@acme/clock/dist/island.js", "export default 1;"),
        ("packages/@acme/clock/package.json", "{}"),
        ("data/timer/timers.json", "[]"),
        ("data/@acme/clock/state.json", "{}"),
        ("plugins.yml", "- id: hello\n  name: ./hello/host.mjs\n"),
        ("plugins.yml.bak", "[]\n"),
        ("safe-mode.json", "{}"),
        ("bisect.json", "{}"),
        ("solo-island.js", "export default 2;"),
        ("other.js", "export default 3;"),
        ("loose/island.js", "export default 4;"),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    dir
}

fn demo() -> Allowed {
    Allowed::from_paths(["hello/island.js", "packages/@acme/clock/dist/island.js", "solo-island.js"])
}

#[test]
fn registered_plugin_code_is_served_with_its_type_and_cors() {
    let dir = scratch("served");
    let allowed = demo();
    let ok = get(Some(&dir), &allowed, "/hello/island.js", "GET");
    assert_eq!(ok.status, OK);
    assert_eq!(ok.content_type, "text/javascript; charset=utf-8");
    assert_eq!(ok.access_control_allow_origin, "*");
    assert_eq!(ok.body, b"export default () => {};");
    assert_eq!(get(Some(&dir), &allowed, "/hello/style.css", "GET").content_type, "text/css; charset=utf-8");
    assert_eq!(status(&dir, &allowed, "/hello/icon.svg"), OK, "the rest of a registered folder loads too");
    assert_eq!(status(&dir, &allowed, "/packages/@acme/clock/dist/island.js"), OK);
    assert_eq!(status(&dir, &allowed, "/packages/@acme/clock/package.json"), OK);
    assert_eq!(status(&dir, &Allowed::default(), "/packages/@acme/clock/dist/island.js"), OK, "installed packages need no registration");
    assert_eq!(status(&dir, &allowed, "/solo-island.js"), OK, "a single file at the top is served when it is the registered one");
    let head = get(Some(&dir), &allowed, "/hello/island.js", "HEAD");
    assert_eq!((head.status, head.body.len()), (OK, 0));
    assert_eq!(get(None, &allowed, "/hello/island.js", "GET").status, NOT_FOUND, "nothing is served while the host is off");
    assert_eq!(get(Some(&dir), &allowed, "/hello/island.js", "POST").status, METHOD_NOT_ALLOWED);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_package_the_host_holds_back_shows_its_pictures_but_hands_out_no_code() {
    let dir = scratch("held");
    std::fs::create_dir_all(dir.join("packages/@acme/clock-face")).unwrap();
    for (file, text) in [("clock/dist/island.css", "a{}"), ("clock/icon.svg", "<svg/>"), ("clock-face/island.js", "export default 5;")] {
        std::fs::write(dir.join("packages/@acme").join(file), text).unwrap();
    }
    let held = client_paths(&json!({ "paths": ["hello/island.js"], "held": ["packages/@acme/clock", "../up", 3] }));
    for path in ["/packages/@acme/clock/dist/island.js", "/packages/@acme/clock/dist/island.css", "/packages/@ACME/Clock/dist/island.JS", "/packages/%40acme/clock/dist/island.js"] {
        assert_eq!(status(&dir, &held, path), NOT_FOUND, "{path}");
    }
    for path in ["/packages/@acme/clock/icon.svg", "/packages/@acme/clock-face/island.js", "/hello/island.js"] {
        assert_eq!(status(&dir, &held, path), OK, "{path}");
    }
    let trusted = client_paths(&json!({ "paths": ["hello/island.js"], "held": [] }));
    assert_eq!(status(&dir, &trusted, "/packages/@acme/clock/dist/island.js"), OK);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plugin_data_config_and_state_files_are_never_served() {
    let dir = scratch("private");
    let greedy = Allowed::from_paths(["data/timer/timers.json", "data/@acme/clock/state.json", "plugins.yml", "plugins.yml.bak", "safe-mode.json", "bisect.json", "Data/timer/timers.json", "PLUGINS.YML"]);
    for allowed in [demo(), greedy] {
        for path in [
            "/data/timer/timers.json",
            "/data/@acme/clock/state.json",
            "/Data/timer/timers.json",
            "/plugins.yml",
            "/plugins.yml.bak",
            "/PLUGINS.YML",
            "/safe-mode.json",
            "/bisect.json",
            "/other.js",
            "/loose/island.js",
            "/hello/missing.js",
            "/dev/hello/island.js",
            "/builtin/timer/island.js",
            "/__shared/missing.js",
            "/",
        ] {
            let response = get(Some(&dir), &allowed, path, "GET");
            assert_eq!(response.status, NOT_FOUND, "{path}");
            assert_eq!(response.content_type, "text/plain; charset=utf-8");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn paths_that_climb_out_or_use_backslashes_are_refused() {
    let dir = scratch("climb");
    std::fs::write(dir.with_extension("secret"), "secret").unwrap();
    let allowed = demo();
    for path in ["/../secret", "/hello/..%2F..%2Fsecret", "/hello/..%2Fdata%2Ftimer%2Ftimers.json", "/hello\\island.js", "/hello%5Cisland.js", "/packages/..%2Fplugins.yml"] {
        assert_eq!(status(&dir, &allowed, path), NOT_FOUND, "{path}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(dir.with_extension("secret"));
}

#[cfg(unix)]
#[test]
fn symlinks_are_checked_where_they_land() {
    let dir = scratch("links");
    let outside = dir.with_extension("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("island.js"), "outside").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("hello/out")).unwrap();
    std::os::unix::fs::symlink(dir.join("data/timer"), dir.join("hello/timer")).unwrap();
    std::os::unix::fs::symlink(dir.join("plugins.yml"), dir.join("packages/@acme/clock/config.yml")).unwrap();
    std::os::unix::fs::symlink(dir.join("hello/island.js"), dir.join("packages/@acme/clock/linked.js")).unwrap();
    let allowed = demo();
    assert_eq!(status(&dir, &allowed, "/hello/out/island.js"), NOT_FOUND, "a link out of the folder");
    assert_eq!(status(&dir, &allowed, "/hello/timer/timers.json"), NOT_FOUND, "a link into data/");
    assert_eq!(status(&dir, &allowed, "/packages/@acme/clock/config.yml"), NOT_FOUND, "a link to plugins.yml");
    assert_eq!(status(&dir, &allowed, "/packages/@acme/clock/linked.js"), OK, "a link to other registered code");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn the_shared_react_modules_come_from_the_app_itself() {
    let dir = std::env::temp_dir();
    let react = get(Some(&dir), &Allowed::default(), "/__shared/react.js", "GET");
    assert_eq!(react.status, OK);
    assert!(String::from_utf8_lossy(&react.body).contains("__FUYU_SHARED__.react"));
    assert_eq!(get(Some(&dir), &Allowed::default(), "/__shared/react-jsx-runtime.js", "GET").status, OK);
    assert_eq!(get(Some(&dir), &Allowed::default(), "/__shared/ui.js", "GET").status, OK, "the UI kit shim is served like React");
}

#[test]
fn registration_keeps_folders_and_single_files_but_not_reserved_names() {
    let allowed = client_paths(&json!({ "paths": ["hello/island.js", "hello/settings.js", "dev-tools/dist/a.js", "solo.js", "packages/@a/b/x.js", "dev/x/a.js", "builtin/timer/a.js", "__shared/react.js", "data/x/a.js", "DATA/x/a.js", "plugins.yml", "../up.js", "/abs.js", "", 3] }));
    assert_eq!(allowed, Allowed::from_paths(["hello/island.js", "dev-tools/dist/a.js", "solo.js"]));
    assert!(allowed.permits("hello/anything.png") && allowed.permits("dev-tools/src/b.js") && allowed.permits("solo.js"));
    assert!(!allowed.permits("hello") && !allowed.permits("solo-other.js") && !allowed.permits("data/x/a.js"));
    assert_eq!(client_paths(&json!({})), Allowed::default());
    assert_eq!(client_paths(&json!({ "paths": "hello/island.js" })), Allowed::default());
}

#[test]
fn the_host_hands_over_its_window_code_and_a_restart_forgets_it() {
    let clients = |paths: serde_json::Value| Event::Notification { method: "clients".into(), params: json!({ "paths": paths }) };
    observe(&Event::State(HostState::Starting { generation: 1 }));
    assert_eq!(registered(), Allowed::default());
    observe(&clients(json!(["hello/island.js"])));
    observe(&Event::State(HostState::Ready { generation: 1, pid: 9, ready: json!({}) }));
    observe(&Event::Notification { method: "log".into(), params: json!({ "paths": ["other/a.js"] }) });
    observe(&Event::Stderr("hello".into()));
    assert_eq!(registered(), Allowed::from_paths(["hello/island.js"]));
    observe(&clients(json!(["solo.js"])));
    assert_eq!(registered(), Allowed::from_paths(["solo.js"]), "each notification replaces the list");
    observe(&Event::State(HostState::Down { generation: 1, reason: "gone".into(), retry_in: std::time::Duration::from_millis(1) }));
    assert_eq!(registered(), Allowed::default());
    observe(&clients(json!(["hello/island.js"])));
    observe(&Event::State(HostState::Stopped));
    assert_eq!(registered(), Allowed::default());
    let (data, project) = dev_space("dev-observe");
    let notify = |params: serde_json::Value| Event::Notification { method: "clients".into(), params };
    observe(&notify(json!({ "paths": ["dev/clock/dist/island.js"], "roots": [{ "prefix": "dev/clock", "dir": project.to_str().unwrap() }] })));
    assert_eq!(get(Some(&data), &registered(), "/dev/clock/dist/island.js", "GET").status, OK);
    observe(&notify(json!({ "paths": ["dev/clock/dist/island.js"] })));
    assert_eq!(get(Some(&data), &registered(), "/dev/clock/dist/island.js", "GET").status, NOT_FOUND, "each notification replaces the roots");
    observe(&notify(json!({ "paths": ["dev/clock/dist/island.js"], "roots": [{ "prefix": "dev/clock", "dir": project.to_str().unwrap() }] })));
    observe(&Event::State(HostState::Stopped));
    assert_eq!(registered(), Allowed::default());
    clear(&[&data, &project]);
}

#[test]
fn private_files_stay_closed_even_when_the_list_names_them() {
    let dir = scratch("untrusted");
    let names = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect();
    let forged = Allowed { listed: Listed { dirs: names(&["data", "Data", "hello"]), files: names(&["plugins.yml", "plugins.yml.bak", "safe-mode.json", "bisect.json"]) }, mounts: Default::default(), held: Default::default() };
    for path in ["/data/timer/timers.json", "/Data/timer/timers.json", "/plugins.yml", "/plugins.yml.bak", "/safe-mode.json", "/bisect.json"] {
        assert_eq!(status(&dir, &forged, path), NOT_FOUND, "{path}");
    }
    assert_eq!(status(&dir, &forged, "/hello/island.js"), OK);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn listed_paths_with_parent_steps_are_ignored() {
    let allowed = client_paths(&json!({ "paths": ["../outside/island.js", "hello/../../outside/island.js", "hello/../data/timer/timers.json", "./../plugins.yml", ".."] }));
    assert_eq!(allowed, Allowed::default());
}

#[test]
fn listed_absolute_paths_are_ignored() {
    let allowed = client_paths(&json!({ "paths": ["/etc/passwd", "/Users/someone/plugin/island.js", "\\\\server\\share\\island.js", "C:\\plugins\\island.js", "/"] }));
    assert_eq!(allowed, Allowed::default());
}

#[cfg(unix)]
#[test]
fn a_listed_folder_that_leads_out_of_the_data_folder_is_refused() {
    let dir = scratch("escape");
    let outside = dir.with_extension("escape-target");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("island.js"), "outside").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("escape")).unwrap();
    std::os::unix::fs::symlink(dir.join("data"), dir.join("into-data")).unwrap();
    let allowed = Allowed::from_paths(["escape/island.js", "into-data/timer/timers.json"]);
    assert_eq!(status(&dir, &allowed, "/escape/island.js"), NOT_FOUND);
    assert_eq!(status(&dir, &allowed, "/into-data/timer/timers.json"), NOT_FOUND);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn before_the_host_sends_its_list_only_shared_modules_and_packages_load() {
    let dir = scratch("unlisted");
    let nothing = Allowed::default();
    assert_eq!(status(&dir, &nothing, "/__shared/react.js"), OK);
    assert_eq!(status(&dir, &nothing, "/packages/@acme/clock/dist/island.js"), OK);
    for path in ["/hello/island.js", "/solo-island.js", "/loose/island.js"] {
        assert_eq!(status(&dir, &nothing, path), NOT_FOUND, "{path}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_plugin_protocol_response_sets_strict_csp_and_nosniff_headers() {
    let dir = scratch("csp");
    let allowed = demo();
    for (path, method) in [
        ("/hello/island.js", "GET"),
        ("/__shared/react.js", "GET"),
        ("/hello/missing.js", "GET"),
        ("/hello/island.js", "POST"),
    ] {
        let response = get(Some(&dir), &allowed, path, method);
        let csp = response.csp.as_str();
        assert_eq!(csp, CSP, "{method} {path}");
        assert_eq!(response.x_content_type_options, "nosniff", "{method} {path}");
        let directives: std::collections::BTreeMap<&str, Vec<&str>> = csp
            .split(';')
            .filter_map(|part| {
                let mut tokens = part.split_whitespace();
                Some((tokens.next()?, tokens.collect()))
            })
            .collect();
        assert_eq!(directives["default-src"], ["'none'"]);
        let scripts = &directives["script-src"];
        assert!(!scripts.contains(&"'unsafe-eval'"));
        assert!(!scripts.contains(&"'unsafe-inline'"));
        assert!(!scripts.iter().any(|source| source.starts_with("https:") || *source == "http:"));
        assert!(scripts.contains(&"'self'") && scripts.contains(&"fuyu-plugin:") && scripts.contains(&"http://fuyu-plugin.localhost"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn dev_space(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let data = scratch(name);
    let project = data.with_extension("project");
    let _ = std::fs::remove_dir_all(&project);
    for folder in ["dist/assets", "src", "node_modules/left-pad"] {
        std::fs::create_dir_all(project.join(folder)).unwrap();
    }
    for (file, text) in [
        ("dist/island.js", "export default 5;"),
        ("dist/assets/chunk.js", "export const chunk = 1;"),
        ("package.json", "{}"),
        (".env", "TOKEN=secret"),
        ("src/island.tsx", "source"),
        ("node_modules/left-pad/index.js", "dependency"),
    ] {
        std::fs::write(project.join(file), text).unwrap();
    }
    (data, project)
}

fn dev_allowed(prefix: &str, project: &std::path::Path, paths: &[&str]) -> Allowed {
    client_paths(&json!({ "roots": [{ "prefix": prefix, "dir": project.to_str().unwrap() }], "paths": paths }))
}

fn clear(dirs: &[&std::path::Path]) {
    for dir in dirs {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_development_folder_outside_the_data_folder_serves_the_window_code_the_host_registered() {
    let (data, project) = dev_space("dev-served");
    let allowed = dev_allowed("dev/clock", &project, &["dev/clock/dist/island.js", "hello/island.js"]);
    let ok = get(Some(&data), &allowed, "/dev/clock/dist/island.js", "GET");
    assert_eq!(ok.status, OK);
    assert_eq!(ok.content_type, "text/javascript; charset=utf-8");
    assert_eq!(ok.body, b"export default 5;");
    assert_eq!(status(&data, &allowed, "/dev/clock/dist/assets/chunk.js"), OK, "the rest of the registered folder loads too");
    assert_eq!(status(&data, &allowed, "/hello/island.js"), OK, "the data folder still works next to it");
    let head = get(Some(&data), &allowed, "/dev/clock/dist/island.js", "HEAD");
    assert_eq!((head.status, head.body.len()), (OK, 0));
    for path in ["/dev/clock/package.json", "/dev/clock/.env", "/dev/clock/src/island.tsx", "/dev/clock/node_modules/left-pad/index.js", "/dev/other/dist/island.js", "/dev/clock", "/dev/clock/", "/dev/clock/dist/missing.js"] {
        assert_eq!(status(&data, &allowed, path), NOT_FOUND, "{path}");
    }
    assert_eq!(status(&data, &Allowed::default(), "/dev/clock/dist/island.js"), NOT_FOUND, "nothing is served before the host registers it");
    assert_eq!(status(&data, &dev_allowed("dev/clock", &project, &[]), "/dev/clock/dist/island.js"), NOT_FOUND, "a folder with no registered file serves nothing");
    let scoped = dev_allowed("dev/@ann/clock", &project, &["dev/@ann/clock/dist/island.js"]);
    assert_eq!(status(&data, &scoped, "/dev/@ann/clock/dist/island.js"), OK);
    assert_eq!(status(&data, &scoped, "/dev/%40ann/clock/dist/assets/chunk.js"), OK);
    clear(&[&data, &project]);
}

#[test]
fn development_paths_that_climb_out_of_their_folder_are_refused() {
    let (data, project) = dev_space("dev-climb");
    std::fs::write(project.with_extension("secret"), "secret").unwrap();
    let allowed = dev_allowed("dev/clock", &project, &["dev/clock/dist/island.js"]);
    for path in [
        "/dev/clock/dist/..%2F.env",
        "/dev/clock/dist/..%2F..%2Fsecret",
        "/dev/clock/../clock/.env",
        "/dev/clock/dist%5C..%5C.env",
        "/dev/clock/dist/..%5C..%5Csecret",
        "/dev/clock/C:%2FWindows%2Fwin.ini",
        "/dev/clock/dist/C:/Windows/win.ini",
        "/dev/clock//server/share/island.js",
        "/dev/clock/%2F%2Fserver%2Fshare%2Fisland.js",
        "/dev/clock/%5C%5Cserver%5Cshare%5Cisland.js",
    ] {
        assert_eq!(status(&data, &allowed, path), NOT_FOUND, "{path}");
    }
    clear(&[&data, &project]);
    let _ = std::fs::remove_file(project.with_extension("secret"));
}

#[cfg(unix)]
#[test]
fn development_folder_links_are_checked_where_they_land() {
    let (data, project) = dev_space("dev-links");
    let outside = project.with_extension("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("island.js"), "outside").unwrap();
    std::os::unix::fs::symlink(&outside, project.join("dist/out")).unwrap();
    std::os::unix::fs::symlink(project.join(".env"), project.join("dist/env.js")).unwrap();
    std::os::unix::fs::symlink(data.join("hello"), project.join("dist/hello")).unwrap();
    std::os::unix::fs::symlink(project.join("dist/island.js"), project.join("dist/linked.js")).unwrap();
    let allowed = dev_allowed("dev/clock", &project, &["dev/clock/dist/island.js"]);
    assert_eq!(status(&data, &allowed, "/dev/clock/dist/out/island.js"), NOT_FOUND, "a link out of the folder");
    assert_eq!(status(&data, &allowed, "/dev/clock/dist/env.js"), NOT_FOUND, "a link to an unregistered file");
    assert_eq!(status(&data, &allowed, "/dev/clock/dist/hello/island.js"), NOT_FOUND, "a link into the data folder");
    assert_eq!(status(&data, &allowed, "/dev/clock/dist/linked.js"), OK, "a link to other registered code");
    clear(&[&data, &project, &outside]);
}

#[test]
fn only_development_roots_with_a_dev_prefix_and_an_absolute_folder_are_kept() {
    let (data, project) = dev_space("dev-roots");
    let dir = project.to_str().unwrap();
    let roots = json!([
        { "prefix": "dev", "dir": dir },
        { "prefix": "dev/a/b/c", "dir": dir },
        { "prefix": "builtin/timer", "dir": dir },
        { "prefix": "packages/x", "dir": dir },
        { "prefix": "dev/../x", "dir": dir },
        { "prefix": "dev/C:", "dir": dir },
        { "prefix": "dev/relative", "dir": "relative/folder" },
        { "prefix": "dev/nodir" },
        { "dir": dir },
        "dev/clock",
    ]);
    let paths = json!(["dev/a/b/c/dist/island.js", "builtin/timer/dist/island.js", "packages/x/dist/island.js", "dev/relative/dist/island.js", "dev/nodir/dist/island.js"]);
    let allowed = client_paths(&json!({ "roots": roots, "paths": paths }));
    assert!(allowed.mounts.is_empty(), "{:?}", allowed.mounts.keys().collect::<Vec<_>>());
    assert_eq!(allowed.listed, Listed::default());
    assert_eq!(client_paths(&json!({ "roots": "dev/clock", "paths": ["dev/clock/dist/island.js"] })), Allowed::default());
    for path in ["/builtin/timer/dist/island.js", "/dev/relative/dist/island.js"] {
        assert_eq!(status(&data, &allowed, path), NOT_FOUND, "{path}");
    }
    clear(&[&data, &project]);
}

const TRY_ID: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

fn try_space(name: &str) -> std::path::PathBuf {
    let dir = scratch(name);
    let folder = dir.join("data/updater/try").join(TRY_ID);
    std::fs::create_dir_all(&folder).unwrap();
    for (file, text) in [("index.html", "<!doctype html><script src=\"./try.js\"></script>"), ("try.js", "document.title = 'tried';"), ("try.css", "body{}"), ("extra.js", "x")] {
        std::fs::write(folder.join(file), text).unwrap();
    }
    dir
}

#[test]
fn a_cached_try_package_is_served_as_a_sandboxed_page_with_its_own_csp() {
    let dir = try_space("try");
    let nothing = Allowed::default();
    for (file, kind) in [("index.html", "text/html; charset=utf-8"), ("try.js", "text/javascript; charset=utf-8"), ("try.css", "text/css; charset=utf-8")] {
        let response = get(Some(&dir), &nothing, &format!("/try/{TRY_ID}/{file}"), "GET");
        assert_eq!(response.status, OK, "{file}");
        assert_eq!(response.content_type, kind, "{file}");
        assert_eq!(response.x_content_type_options, "nosniff");
        let csp = response.csp.as_str();
        assert_eq!(csp, try_csp(TRY_ID));
        assert!(csp.ends_with("; sandbox allow-scripts"));
        assert!(csp.contains("connect-src 'none'") && csp.contains("default-src 'none'") && csp.contains("form-action 'none'"));
        assert!(!csp.contains("https:") && !csp.contains("'unsafe-inline'") && !csp.contains("'unsafe-eval'"));
        assert!(csp.contains(&format!("script-src 'self' fuyu-plugin://localhost/try/{TRY_ID}/ http://fuyu-plugin.localhost/try/{TRY_ID}/;")));
    }
    let head = get(Some(&dir), &nothing, &format!("/try/{TRY_ID}/index.html"), "HEAD");
    assert_eq!(head.status, OK);
    assert!(head.body.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_try_route_takes_only_a_hash_folder_and_its_three_files() {
    let dir = try_space("try-refused");
    let nothing = Allowed::default();
    let upper = TRY_ID.to_ascii_uppercase();
    let short = &TRY_ID[..40];
    for path in [
        format!("/try/{TRY_ID}/extra.js"),
        format!("/try/{TRY_ID}/sub/index.html"),
        format!("/try/{upper}/index.html"),
        format!("/try/{short}/index.html"),
        format!("/try/{TRY_ID}"),
        "/try/index.html".to_string(),
        format!("/data/updater/try/{TRY_ID}/index.html"),
        format!("/try/{TRY_ID}/../{TRY_ID}/index.html"),
    ] {
        assert_eq!(status(&dir, &nothing, &path), NOT_FOUND, "{path}");
    }
    assert_eq!(get(Some(&dir), &nothing, &format!("/try/{TRY_ID}/index.html"), "POST").status, METHOD_NOT_ALLOWED);
    assert_eq!(get(None, &nothing, &format!("/try/{TRY_ID}/index.html"), "GET").status, NOT_FOUND);
    let claimed = Allowed::from_paths(["try/island.js"]);
    std::fs::create_dir_all(dir.join("try")).unwrap();
    std::fs::write(dir.join("try/island.js"), "x").unwrap();
    assert_eq!(status(&dir, &claimed, "/try/island.js"), NOT_FOUND, "a plugin cannot register code under try/");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_try_folder_or_file_that_links_elsewhere_is_refused() {
    let dir = try_space("try-links");
    let nothing = Allowed::default();
    let other = "1".repeat(64);
    std::os::unix::fs::symlink(dir.join("hello"), dir.join("data/updater/try").join(&other)).unwrap();
    std::fs::rename(dir.join("hello/island.js"), dir.join("hello/try.js")).unwrap();
    assert_eq!(status(&dir, &nothing, &format!("/try/{other}/try.js")), NOT_FOUND, "a linked folder");
    let folder = dir.join("data/updater/try").join(TRY_ID);
    std::fs::remove_file(folder.join("try.css")).unwrap();
    std::os::unix::fs::symlink(dir.join("plugins.yml"), folder.join("try.css")).unwrap();
    assert_eq!(status(&dir, &nothing, &format!("/try/{TRY_ID}/try.css")), NOT_FOUND, "a linked file");
    let _ = std::fs::remove_dir_all(&dir);
}
