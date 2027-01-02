use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use fuyu_api::{Manifest, OLDEST_PAGE_NSH, PAGE_NSH, PageMisfit, page_nsh_fits};
use serde_json::Value;
use tempfile::TempDir;

use crate::{Failed, node::assets};

const FOLDER: &str = "native-page";
const SCRIPT: &str = "main.js";
const SCRIPT_BYTES: u64 = 2 << 20;
const SAID_CHARS: usize = 4000;
const PROGRAM: &str = "FUYU_NSH";
const CHECKER: &str = "NSH_TSC";
const MADE_BY_NSH: &str = ".nsh";
const ENTRY: &str = "main.tsx";
const KIT: &str = "fuyu.ts";
const KIT_TEXT: &str = include_str!("../../node/examples/native-page/page/fuyu.ts");
const SETTINGS: [(&str, &str); 2] = [
    ("nsh.json", include_str!("../../node/examples/native-page/page/nsh.json")),
    ("tsconfig.json", include_str!("../../node/examples/native-page/page/tsconfig.json")),
];

fn source(manifest: &Manifest) -> Option<(usize, String)> {
    manifest.points.iter().enumerate()
        .find_map(|(at, point)| point.native_page_source().ok().flatten().map(|path| (at, path.to_owned())))
}

pub(crate) fn watched(dir: &Path) -> Option<PathBuf> {
    let read = |name| std::fs::read_to_string(dir.join(name)).ok();
    let fields = if crate::node::selected(dir) {
        serde_json::from_str::<Value>(&read("package.json")?).ok()?["fuyu"].take()
    } else {
        toml::from_str::<Value>(&read("Cargo.toml")?).ok()?["package"]["metadata"]["fuyu"].take()
    };
    let path = fields["points"].as_array()?.iter().find_map(|point| point["native_page"].as_str())?;
    let folder = path.split('/').next().filter(|first| path.ends_with(".tsx") && !matches!(*first, "" | "." | ".."))?;
    Some(dir.join(folder))
}

pub(crate) fn is_made_by_nsh(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == MADE_BY_NSH)
}

fn sync_nsh_entry(file: &Path, default_text: &str, entry: &str) -> Result<(), Failed> {
    let Ok(existing) = std::fs::read_to_string(file) else { return Ok(()) };
    let (Ok(current), Ok(template)) = (serde_json::from_str::<Value>(&existing), serde_json::from_str::<Value>(default_text)) else {
        return Ok(());
    };
    let (Some(now), Some(base)) = (current.as_object(), template.as_object()) else { return Ok(()) };
    if now.len() == base.len()
        && now.get("capabilities") == base.get("capabilities")
        && now.get("entry").and_then(Value::as_str).is_some_and(|old| old != entry)
    {
        std::fs::write(file, default_text.replace(ENTRY, entry))?;
    }
    Ok(())
}

fn furnish(folder: &Path, entry: &str) -> Result<(), Failed> {
    let kit = folder.join(KIT);
    let first = |text: &str| text.lines().next().map(|line| line.trim_end().to_owned());
    let old = std::fs::read_to_string(&kit).ok();
    let is_ours = old.as_deref().is_none_or(|old| first(old) == first(KIT_TEXT));
    if is_ours && old.as_deref() != Some(KIT_TEXT) {
        std::fs::write(&kit, KIT_TEXT)?;
    }
    for (name, text) in SETTINGS {
        let file = folder.join(name);
        if !file.exists() {
            std::fs::write(file, text.replace(ENTRY, entry))?;
        } else if name == "nsh.json" {
            sync_nsh_entry(&file, text, entry)?;
        }
    }
    Ok(())
}

fn install_help() -> String {
    format!(
        "  macOS: curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v{PAGE_NSH} sh\n  Windows: $env:NSH_VERSION='v{PAGE_NSH}'; irm https://nsh.dev/install.ps1 | iex\n  装在别处就用 {PROGRAM} 写程序的路径 / set {PROGRAM} to its path when it is elsewhere"
    )
}

fn said(output: &Output) -> String {
    let text = [&output.stdout, &output.stderr].map(|part| String::from_utf8_lossy(part).trim().to_owned()).join("\n");
    text.trim().chars().take(SAID_CHARS).collect()
}

fn version(said: &str) -> Option<&str> {
    said.trim().strip_prefix("nsh ")?.split_whitespace().next()
}

fn suits(version: &str) -> Result<(), Failed> {
    let wanted = if OLDEST_PAGE_NSH == PAGE_NSH { PAGE_NSH.to_owned() } else { format!("{OLDEST_PAGE_NSH} – {PAGE_NSH}") };
    page_nsh_fits(version).map_err(|why| {
        let why = if why == PageMisfit::TooNew { "太新 / too new" } else { "太旧 / too old" };
        Failed(format!("NSH {version} {why}，浮屿用 / Fuyu uses {wanted}\n{}", install_help()))
    })
}

struct Nsh {
    program: PathBuf,
    checker: Option<PathBuf>,
    version: String,
}

impl Nsh {
    fn find(dir: &Path) -> Result<Self, Failed> {
        let program = std::env::var_os(PROGRAM).filter(|path| !path.is_empty()).map_or_else(|| PathBuf::from("nsh"), PathBuf::from);
        let output = Command::new(&program).arg("--version").stdin(Stdio::null()).output().map_err(|error| {
            Failed(format!("没找到 NSH 的命令行，编原生页面要用它 / nsh was not found, native pages are built with it: {error}\n{}", install_help()))
        })?;
        let text = String::from_utf8_lossy(&output.stdout);
        let version = version(&text)
            .ok_or_else(|| Failed(format!("{} 不是 NSH 的命令行 / is not the nsh command\n{}", program.display(), install_help())))?;
        suits(version)?;
        let own = dir.join("node_modules").join(".bin").join(if cfg!(windows) { "tsc.cmd" } else { "tsc" });
        let checker = (std::env::var_os(CHECKER).is_none() && own.is_file()).then_some(own);
        Ok(Self { program, checker, version: version.to_owned() })
    }

    fn run(&self, what: &str, entry: &Path, more: &[&OsStr]) -> Result<Vec<String>, Failed> {
        let mut command = Command::new(&self.program);
        command.arg(what).arg(entry).args(more).stdin(Stdio::null());
        if let Some(checker) = &self.checker {
            command.env(CHECKER, checker);
        }
        let output = command.output()?;
        let said = said(&output);
        if !output.status.success() {
            return Err(Failed(format!("原生页面没编过 / the native page did not build: nsh {what}\n{said}")));
        }
        Ok(said.lines().filter(|line| line.starts_with("warn")).map(str::to_owned).collect())
    }
}

fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn skip_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches(|c: char| c == ';' || c == '\u{feff}' || c.is_whitespace());
        if let Some(rest) = text.strip_prefix("//") {
            text = rest.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(rest) = text.strip_prefix("/*") {
            let Some((_, after)) = rest.split_once("*/") else { return "" };
            text = after;
        } else {
            return text;
        }
    }
}

fn imports(script: &str) -> Vec<(&str, &str)> {
    let mut left = skip_trivia(script);
    let mut found = Vec::new();
    while let Some(rest) = left
        .strip_prefix("import")
        .filter(|rest| !rest.as_bytes().first().copied().is_some_and(is_ident) && !skip_trivia(rest).starts_with(['(', '.']))
    {
        let Some(start) = rest.find(['"', '\'']) else { break };
        let head = &rest[..start];
        let (quote, after) = rest[start..].split_at(1);
        let Some((name, after)) = after.split_once(quote) else { break };
        found.push((head, name));
        left = skip_trivia(after);
    }
    found
}

fn modules(script: &str) -> Vec<&str> {
    imports(script).into_iter().map(|(_, name)| name).collect()
}

fn imports_host(head: &str) -> bool {
    let trimmed = skip_trivia(head);
    if trimmed.starts_with('*') {
        return true;
    }
    if let Some((_, inside)) = trimmed.split_once('{') {
        let Some((list, _)) = inside.split_once('}') else { return false };
        return list.split(',').any(|item| skip_trivia(item).split_whitespace().next() == Some("host"));
    }
    trimmed.split_once(',').is_some_and(|(_, rest)| skip_trivia(rest).starts_with('*'))
}

fn posts_ready(script: &str) -> bool {
    let bytes = script.as_bytes();
    for (at, _) in script.match_indices("post") {
        if at > 0 && is_ident(bytes[at - 1]) {
            continue;
        }
        let Some(rest) = script[at + 4..].trim_start().strip_prefix('(') else { continue };
        let rest = rest.trim_start();
        let Some(quote) = rest.as_bytes().first().copied().filter(|b| matches!(b, b'"' | b'\'' | b'`')) else { continue };
        let Some(rest) = rest[1..].strip_prefix("ready") else { continue };
        let Some(rest) = rest.strip_prefix(quote as char) else { continue };
        if rest.trim_start().starts_with([')', ',']) {
            return true;
        }
    }
    false
}

fn signals_ready(script: &str) -> bool {
    imports(script).into_iter().any(|(head, name)| name == "nsh" && imports_host(head)) && posts_ready(script)
}

pub(crate) fn inspect(script: &Path) -> Result<(), Failed> {
    let bytes = std::fs::metadata(script)?.len();
    if bytes > SCRIPT_BYTES {
        return Err(Failed(format!("页面的脚本有 {bytes} 字节，超过 2 MiB / the page's script exceeds 2 MiB")));
    }
    let code = std::fs::read_to_string(script)?;
    let strangers: Vec<_> = modules(&code).into_iter().filter(|name| !matches!(*name, "nsh" | "nsh/base") && !name.starts_with("nsh:")).collect();
    if !strangers.is_empty() {
        return Err(Failed(format!("页面里只能用 nsh 和 nsh/base / a page may only use nsh and nsh/base, not: {}", strangers.join(", "))));
    }
    if !signals_ready(&code) {
        return Err(Failed(
            "页面编出来的脚本没有通知浮屿已准备好，请确认入口文件引入了 ./fuyu（只写 import { fuyu } from './fuyu' 但没使用会被编译器删掉，可改写为 import './fuyu' 或使用 fuyu） / the built page never signals ready; make sure the entry imports ./fuyu (an unused `{ fuyu }` import is elided, so use `fuyu` or `import './fuyu'`)"
                .to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn make(dir: &Path, manifest: &mut Manifest) -> Result<Option<TempDir>, Failed> {
    let Some((at, source)) = source(manifest) else { return Ok(None) };
    if dir.join("assets").join(FOLDER).exists() {
        return Err(Failed(format!("assets/{FOLDER} 留给编好的页面，换个名字 / assets/{FOLDER} is kept for the built page, rename yours")));
    }
    let dir = std::path::absolute(dir)?;
    let entry = source.split('/').fold(dir.clone(), |path, part| path.join(part));
    let (Some(folder), Some(name)) = (entry.parent(), entry.file_name().and_then(OsStr::to_str)) else {
        return Err(Failed(format!("找不到页面 / page not found: {source}")));
    };
    let nsh = Nsh::find(&dir)?;
    furnish(folder, name)?;
    for warning in nsh.run("check", &entry, &[])? {
        eprintln!("{warning}");
    }
    let work = tempfile::tempdir()?;
    let (out, page) = (work.path().join("out"), work.path().join(FOLDER));
    nsh.run("build", &entry, &[OsStr::new("--release"), OsStr::new("--out"), out.as_os_str()])?;
    let script = out.join("bundle.js");
    inspect(&script)?;
    std::fs::create_dir_all(&page)?;
    if out.join("assets").is_dir() {
        assets(&out.join("assets"), Some(&page))?;
    }
    std::fs::copy(script, page.join(SCRIPT))?;
    let fields = &mut manifest.points[at].extra;
    fields.insert("native_page".to_owned(), format!("assets/{FOLDER}/{SCRIPT}").into());
    fields.insert("nsh".to_owned(), nsh.version.into());
    Ok(Some(work))
}

pub(crate) fn place(page: Option<&TempDir>, to: &Path) -> Result<(), Failed> {
    page.map_or(Ok(()), |page| {
        std::fs::create_dir_all(to)?;
        assets(&page.path().join(FOLDER), Some(&to.join(FOLDER)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_names_its_modules_at_the_start() {
        let script = "\u{feff}/* header */\nimport*as e from\"nsh:rt\";// region\nimport{a as t}from\"nsh:rt\";import {b} from 'nsh/desktop'\nimport \"x\";let s=`import y from \"z\"`;";
        assert_eq!(modules(script), ["nsh:rt", "nsh:rt", "nsh/desktop", "x"]);
        assert!(modules("const a=1").is_empty() && modules("import(\"a\")").is_empty() && modules("imported(\"a\")").is_empty());
    }

    #[test]
    fn only_the_nsh_fuyu_draws_with_is_taken() {
        assert_eq!(version("nsh 0.12.0 (7b4d3a7)\n"), Some("0.12.0"));
        assert_eq!(version("something else"), None);
        assert!(suits(PAGE_NSH).is_ok());
        let why = suits("99.0.0").unwrap_err().0;
        assert!(why.contains("too new") && why.contains(&format!("NSH_VERSION=v{PAGE_NSH}")), "{why}");
    }

    #[test]
    fn the_folder_gets_what_it_lacks_and_keeps_what_the_author_wrote() {
        let folder = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.path().join(name)).unwrap();
        std::fs::write(folder.path().join("tsconfig.json"), "{}").unwrap();
        furnish(folder.path(), "board.tsx").unwrap();
        assert_eq!(read(KIT), KIT_TEXT);
        assert!(read("nsh.json").contains("board.tsx") && read("tsconfig.json") == "{}");
        let first = KIT_TEXT.lines().next().unwrap();
        std::fs::write(folder.path().join(KIT), format!("{first}\nold")).unwrap();
        furnish(folder.path(), "board.tsx").unwrap();
        assert_eq!(read(KIT), KIT_TEXT);
        std::fs::write(folder.path().join(KIT), "export const mine = 1").unwrap();
        furnish(folder.path(), "board.tsx").unwrap();
        assert_eq!(read(KIT), "export const mine = 1");
        furnish(folder.path(), "next.tsx").unwrap();
        assert!(read("nsh.json").contains("next.tsx"));
        std::fs::write(folder.path().join("nsh.json"), r#"{"entry":"custom.tsx","capabilities":{"host":["send"]},"extra":true}"#).unwrap();
        furnish(folder.path(), "other.tsx").unwrap();
        assert!(read("nsh.json").contains("custom.tsx"));
    }

    #[test]
    fn the_source_folder_is_watched_for_both_kinds_of_plugin() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(watched(dir.path()), None);
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\n[[package.metadata.fuyu.points]]\nnative_page = \"ui/page/main.tsx\"").unwrap();
        assert_eq!(watched(dir.path()), Some(dir.path().join("ui")));
        std::fs::write(dir.path().join("package.json"), r#"{ "fuyu": { "points": [{}, { "native_page": "page/main.tsx" }] } }"#).unwrap();
        assert_eq!(watched(dir.path()), Some(dir.path().join("page")));
    }

    #[test]
    fn built_script_must_signal_ready() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("bundle.js");
        for bad in [
            "import{mount,View}from\"nsh\";mount(()=>null);",
            "import{host}from\"nsh\";host.post(\"send\",1);",
            "import{mount as host}from\"nsh\";host.post(\"ready\");",
            "import{host}from\"nsh\";repost(\"ready\");",
            "import/* * */{View}from\"nsh\";host.post(\"ready\");",
            "import{host}from\"nsh\";\n// comment\nimport{x}from\"nsh/desktop\";\nhost.post(\"ready\");",
        ] {
            std::fs::write(&script, bad).unwrap();
            assert!(inspect(&script).is_err(), "{bad}");
        }
        std::fs::write(&script, "import{mount,View}from\"nsh\";mount(()=>null);").unwrap();
        let why = inspect(&script).unwrap_err().0;
        assert!(why.contains("./fuyu") && why.contains("ready"), "{why}");
        for good in [
            "import{host as e,signal as s}from\"nsh\";setTimeout(()=>e.post(\"ready\"),0);",
            "import * as n from 'nsh'; setTimeout(() => n.host.post('ready'), 0);",
            "import { host } from \"nsh\"; host.post(`ready`, null);",
            "\u{feff}/*! MIT */\nimport { element } from \"nsh:rt\";\n//#region main.tsx\nimport { host as e } from \"nsh\";\ne.post(\"ready\");",
        ] {
            std::fs::write(&script, good).unwrap();
            assert!(inspect(&script).is_ok(), "{good}");
        }
    }
}
