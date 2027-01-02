use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use fuyu_api::PluginRuntime;
use fuyu_command::pack;
use tempfile::TempDir;
use zip::{CompressionMethod, ZipArchive};

const MANIFEST: &str = r#"id = "@author/count"
version = "1.2.3"
license = "MIT"
title = { zh = "计数", en = "Count" }
summary = { zh = "说明", en = "Summary" }
icon = "assets/图 标.svg"
categories = ["tools"]
"#;
const ICON: &str = "assets/图 标.svg";
const WASM: &[u8] = b"\0asm\x01\0\0\0";
const NODE: &[u8] = b"throw new Error('must never run');\n";

struct Build {
    home: TempDir,
    dir: PathBuf,
    out: PathBuf,
}

impl Build {
    fn empty() -> Self {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("构建 目录");
        let out = home.path().join("我的 插件.fuyu");
        fs::create_dir(&dir).unwrap();
        Self { home, dir, out }
    }

    fn new(runtime: &str) -> Self {
        let build = Self::empty();
        let mut text = MANIFEST.to_owned();
        if !runtime.is_empty() {
            text.push_str(&format!("runtime = \"{runtime}\"\n"));
        }
        build.put("plugin.toml", text);
        build.put(ICON, b"<svg/>");
        if runtime == "node" {
            build.put("plugin.mjs", NODE);
        } else {
            build.put("plugin.wasm", WASM);
        }
        build
    }

    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let target = self.dir.join(name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }

    fn remove(&self, name: &str) {
        fs::remove_file(self.dir.join(name)).unwrap();
    }

    fn refused(&self, needles: &[&str]) {
        let message = pack(&self.dir, &self.out).unwrap_err().0;
        for part in needles {
            assert!(message.contains(part), "missing {part:?} in {message}");
        }
        assert!(!self.out.exists());
        assert_eq!(fs::read_dir(self.home.path()).unwrap().count(), 1, "left a temporary file");
    }
}

fn cli() -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_fuyu"));
    cli.args(["plugin", "pack"]).env("CARGO", "no-cargo").env("PATH", "");
    cli
}

fn read_back(build: &Build, expected: &[&str]) {
    let mut file = File::open(&build.out).unwrap();
    let mut zip = ZipArchive::new(File::open(&build.out).unwrap()).unwrap();
    assert_eq!(zip.len(), expected.len());
    for (i, &name) in expected.iter().enumerate() {
        let mut entry = zip.by_index(i).unwrap();
        assert_eq!(entry.name().unwrap(), name);
        assert_eq!(entry.name_raw(), name.as_bytes());
        if !name.is_ascii() {
            for offset in [entry.header_start() + 6, entry.central_header_start() + 8] {
                let mut flags = [0u8; 2];
                file.seek(SeekFrom::Start(offset)).unwrap();
                file.read_exact(&mut flags).unwrap();
                assert_ne!(u16::from_le_bytes(flags) & (1 << 11), 0, "{name}");
            }
        }
        assert!(matches!(entry.compression(), CompressionMethod::Deflated | CompressionMethod::Stored));
        assert_eq!(entry.unix_mode().unwrap() & 0o777, 0o644);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, fs::read(build.dir.join(name)).unwrap(), "{name}");
    }
}

#[test]
fn minimal_packages_keep_the_original_manifest_and_single_entry_at_the_root() {
    for (runtime, expected, entry, label) in [
        ("", PluginRuntime::Rust, "plugin.wasm", "Rust 插件"),
        ("rust", PluginRuntime::Rust, "plugin.wasm", "Rust 插件"),
        ("node", PluginRuntime::Node, "plugin.mjs", "Node 插件"),
    ] {
        let build = Build::new(runtime);
        let packed = pack(&build.dir, &build.out).unwrap();
        assert_eq!(packed.id, "@author/count");
        assert_eq!(packed.version, "1.2.3");
        assert_eq!(packed.runtime, expected);
        assert_eq!(packed.file, build.out);
        assert_eq!(packed.bytes, build.out.metadata().unwrap().len());
        assert!(packed.to_string().contains(label));
        let mut names = [ICON, "plugin.toml", entry];
        names.sort();
        read_back(&build, &names);
    }
}

#[test]
fn node_cli_reports_an_unreviewed_file_and_preserves_documents_and_nested_assets() {
    let build = Build::new("node");
    build.put("THIRD_PARTY_NOTICES", "third party\r\n");
    build.put("README.md", "说明\n");
    build.put("LICENSE", b"MIT");
    build.put("CHANGELOG.md", b"1.2.3");
    build.put("assets/词 表/空.txt", b"");
    build.put("assets/词 表/表.bin", [0, 1, 255, 0, 42]);
    let result = cli().arg(&build.dir).arg("--out").arg(&build.out).output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let text = String::from_utf8(result.stdout).unwrap();
    for word in ["@author/count", "1.2.3", "Node 插件", "本地未审核包", "unreviewed", "我的 插件.fuyu"] {
        assert!(text.contains(word), "{text}");
    }
    assert!(text.contains(&build.out.metadata().unwrap().len().to_string()));
    read_back(&build, &[
        "CHANGELOG.md", "LICENSE", "README.md", "THIRD_PARTY_NOTICES",
        ICON, "assets/词 表/空.txt", "assets/词 表/表.bin", "plugin.mjs", "plugin.toml",
    ]);
}

#[test]
fn file_order_and_modification_times_do_not_change_archive_bytes() {
    for runtime in ["rust", "node"] {
        let build = Build::new(runtime);
        let names = ["assets/z.txt", "assets/a.txt", "README.md"];
        for name in names {
            build.put(name, name);
        }
        pack(&build.dir, &build.out).unwrap();
        for name in names {
            build.remove(name);
        }
        for name in names.into_iter().rev() {
            build.put(name, name);
            let file = File::options().write(true).open(build.dir.join(name)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
        }
        let second = build.home.path().join("second.fuyu");
        pack(&build.dir, &second).unwrap();
        assert_eq!(fs::read(build.out).unwrap(), fs::read(second).unwrap());
    }
}

#[test]
fn missing_or_ambiguous_arguments_show_a_complete_command() {
    for args in [
        &[][..], &["dir"], &["--out", "demo.fuyu"], &["dir", "--out"],
        &["dir", "--out", "demo.zip"], &["dir", "--out", "a.fuyu", "--out", "b.fuyu"],
        &["first", "second", "--out", "demo.fuyu"], &["dir", "--out", "demo.fuyu", "--sign"],
    ] {
        let output = cli().args(args).output().unwrap();
        assert!(!output.status.success(), "{args:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("fuyu plugin pack out/demo --out demo.fuyu"), "{text}");
    }
}

#[test]
fn wrong_missing_and_duplicate_entries_identify_the_runtime_and_fix() {
    Build::empty().refused(&["plugin.toml", "fuyu plugin build"]);
    for (runtime, required, other) in [
        ("rust", "plugin.wasm", "plugin.mjs"), ("node", "plugin.mjs", "plugin.wasm"),
    ] {
        let build = Build::new(runtime);
        build.put(other, b"extra");
        build.refused(&[required, other, runtime, "keep only"]);
        build.remove(required);
        build.refused(&[other, required, runtime]);
        build.remove(other);
        build.refused(&[required, runtime, "missing", "rebuild"]);
        build.put(required, b"");
        build.refused(&[required, "empty"]);
    }
    let build = Build::new("node");
    build.remove("plugin.mjs");
    build.put("Plugin.MJS", NODE);
    build.refused(&["Plugin.MJS", "plugin.mjs", "rename"]);
}

#[test]
fn manifest_issues_include_locations_and_fixes() {
    let build = Build::new("");
    build.put("plugin.toml", MANIFEST.replace("1.2.3", "bad").replace("[\"tools\"]", "[]"));
    build.refused(&["plugin.toml:2:", "invalid version", "0.1.0", "plugin.toml:7:", "categories"]);
    build.put("plugin.toml", format!("{MANIFEST}runtime = \"other\"\n"));
    build.refused(&["plugin.toml:8:", "runtime", "rust", "node"]);
    build.put("plugin.toml", MANIFEST.replace("@author/", "@fuyu/"));
    build.refused(&["plugin.toml", "@fuyu/", "@author/name"]);
    build.put("plugin.toml", MANIFEST);
    build.remove(ICON);
    build.refused(&["plugin.toml:6:", "assets/", "icon"]);
}

#[test]
fn legacy_node_and_resources_have_separate_guidance() {
    let old = Build::new("node");
    old.remove("plugin.mjs");
    old.put("dist/index.js", "legacy");
    old.put("package.json", "{}");
    old.refused(&["dist", "plugin.mjs", "package.json"]);
    let resources = Build::new("");
    resources.remove("plugin.wasm");
    resources.put("plugin.toml", format!("{MANIFEST}themes = [{{ id = \"dark\" }}]\n"));
    resources.refused(&["plugin.toml", "纯资源包", "resource-only"]);
}

#[test]
fn extra_files_and_folders_are_reported_together_not_silently_bundled() {
    let build = Build::new("node");
    let extras = [
        "Cargo.toml", "src/lib.rs", "node_modules/b/index.js", "fuyu-signature.json", "install.sh",
        "assets/modules/Node_Modules/code", "assets/postinstall.js", "assets/evil.DLL",
        "assets/Test.app/data", "assets/fuyu-signature.json", "assets/other.node", "assets/install.py",
    ];
    for path in extras {
        build.put(path, "extra");
    }
    build.refused(&[
        "Cargo.toml", "src", "node_modules", "fuyu-signature.json", "install.sh",
        "assets/modules/Node_Modules", "postinstall.js", "evil.DLL", "Test.app",
        "assets/fuyu-signature.json", "other.node", "install.py", "move it out",
    ]);
}

#[test]
fn a_script_is_packed_only_in_the_folder_of_a_page() {
    for page in ["page = \"assets/board/index.html\"", "native_page = \"assets/board/main.js\", nsh = \"0.12.0\""] {
        let build = Build::new("rust");
        build.put("plugin.toml", format!("points = [{{ kind = \"plugin-window/v1\", id = \"board\", title = {{ zh = \"板\", en = \"Board\" }}, {page} }}]\n{MANIFEST}"));
        build.put("assets/board/index.html", "<p>");
        build.put("assets/board/main.js", "import { host } from \"nsh\"; host.post(\"ready\");\n");
        build.put("assets/other/more.js", "1");
        build.refused(&["assets/other/more.js", "folder of a page"]);
        build.remove("assets/other/more.js");
        pack(&build.dir, &build.out).unwrap();
    }
}

#[test]
fn native_page_packages_warn_about_trial_fallback_and_validate_script() {
    let build = Build::new("rust");
    let manifest = |nsh: &str| {
        format!(
            "points = [{{ kind = \"plugin-window/v1\", id = \"board\", title = {{ zh = \"板\", en = \"Board\" }}, native_page = \"assets/native-page/main.js\"{nsh} }}]\n{MANIFEST}"
        )
    };
    build.put("plugin.toml", manifest(", nsh = \"0.12.0\""));
    build.put("assets/native-page/main.js", "import { host, View } from \"nsh\"; host.post(\"ready\");\n");
    let packed = pack(&build.dir, &build.out).unwrap();
    assert!(packed.warnings.iter().any(|w| w.contains(".fuyu") && w.contains("view")), "{:?}", packed.warnings);
    fs::remove_file(&build.out).unwrap();

    build.put("assets/native-page/main.js", "import { View } from \"nsh\";\n");
    build.refused(&["assets/native-page/main.js", "./fuyu", "ready"]);

    build.put("assets/native-page/main.js", "import { x } from \"nsh/desktop\";\n");
    build.refused(&["assets/native-page/main.js", "nsh/desktop"]);

    build.put("assets/native-page/main.js", "import { host, View } from \"nsh\"; host.post(\"ready\");\n");
    build.put("plugin.toml", manifest(", nsh = \"0.1.0\""));
    build.refused(&["plugin.toml", "nsh"]);
}

#[test]
fn disguised_programs_fail_without_leaving_a_partial_archive() {
    let build = Build::new("rust");
    for bad in [
        &b"MZ"[..], b"#!/bin/sh\n", b"\x7fELF", b"\xfe\xed\xfa\xcf", b"\xca\xfe\xba\xbf",
    ] {
        build.put("assets/test.dat", bad);
        build.refused(&["test.dat", "program"]);
    }
    build.remove("assets/test.dat");
    build.put("plugin.toml", format!("#!script\n{MANIFEST}"));
    build.refused(&["plugin.toml", "program"]);
}

#[test]
fn case_and_unicode_collisions_include_directory_names() {
    for (first, second) in [
        ("assets/straße.txt", "assets/STRASSE.txt"),
        ("assets/R/one", "assets/r/two"),
        ("assets/é.svg", "assets/e\u{301}.svg"),
        ("assets/é/one", "assets/E\u{301}/two"),
    ] {
        let build = Build::new("");
        build.put(first, "one");
        let second_name = second.strip_suffix("/two").unwrap_or(second);
        if !build.dir.join(second_name).exists() {
            build.put(second, "two");
            build.refused(&["assets/", "重名", "rename"]);
        }
    }
}

#[test]
fn portable_names_and_path_lengths_are_required() {
    let build = Build::new("");
    for file in ["NUL.fuyu", "con.fuyu", "lpt¹.fuyu", "COM0.fuyu", "file:stream.fuyu", "file.zip"] {
        let path = build.home.path().join(file);
        let error = pack(&build.dir, &path).unwrap_err();
        assert!(error.0.contains("--out"), "{file} {error}");
    }
    build.put(&format!("assets/{}", "图".repeat(65)), b"small");
    build.refused(&["assets/", "200", "shorten"]);
}

#[test]
fn refuses_output_inside_the_build_tree_and_preserves_existing_targets() {
    let build = Build::new("node");
    for inside in ["copy.fuyu", "assets/copy.fuyu", "assets/../copy.fuyu", "assets/new/copy.fuyu"] {
        let target = build.dir.join(inside);
        let error = pack(&build.dir, &target).unwrap_err();
        assert!(error.0.contains("--out"), "{inside} {error}");
        assert!(!target.exists());
    }
    assert!(!build.dir.join("assets/new").exists());
    fs::write(&build.out, b"original").unwrap();
    let error = pack(&build.dir, &build.out).unwrap_err();
    assert!(error.0.contains("already exists"), "{error}");
    assert_eq!(fs::read(&build.out).unwrap(), b"original");
    assert_eq!(fs::read_dir(build.home.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn links_cannot_import_files_or_redirect_output_into_the_input() {
    use std::os::unix::fs::symlink;

    let build = Build::new("");
    symlink(build.dir.join("plugin.toml"), build.dir.join("assets/link")).unwrap();
    build.refused(&["link", "regular file"]);
    build.remove("assets/link");
    let alias = build.home.path().join("alias");
    symlink(build.dir.join("assets"), &alias).unwrap();
    let error = pack(&build.dir, &alias.join("out.fuyu")).unwrap_err();
    assert!(error.0.contains("outside"), "{error}");
    assert!(!build.dir.join("assets/out.fuyu").exists());
}

#[cfg(windows)]
#[test]
fn a_locked_input_is_reported_by_name_and_never_published() {
    use std::os::windows::fs::OpenOptionsExt;

    let build = Build::new("node");
    let _lock = File::options().read(true).share_mode(0).open(build.dir.join("plugin.mjs")).unwrap();
    build.refused(&["plugin.mjs"]);
}

#[test]
fn entry_limits_are_inclusive_and_wasm_warnings_do_not_block_packing() {
    for (runtime, name, limit) in [("node", "plugin.mjs", 5 << 20), ("rust", "plugin.wasm", 1 << 20)] {
        let build = Build::new(runtime);
        let file = File::options().write(true).open(build.dir.join(name)).unwrap();
        file.set_len(limit + 1).unwrap();
        build.refused(&[name, if runtime == "node" { "5 MiB" } else { "1048576" }]);
        file.set_len(limit).unwrap();
        drop(file);
        let packed = pack(&build.dir, &build.out).unwrap();
        assert_eq!(packed.warnings.is_empty(), runtime == "node");
    }
}

#[test]
fn expanded_size_and_item_count_are_limited_before_compression() {
    let build = Build::new("rust");
    File::create(build.dir.join("assets/large")).unwrap().set_len(100 << 20).unwrap();
    build.refused(&["100 MiB"]);
    build.remove("assets/large");
    for n in 0..4997 {
        File::create(build.dir.join(format!("assets/{n}"))).unwrap();
    }
    build.refused(&["5000"]);
}

#[test]
fn large_incompressible_output_is_removed_after_finalizing_the_zip() {
    let build = Build::new("node");
    let mut file = File::create(build.dir.join("assets/noise.bin")).unwrap();
    file.write_all(b"data").unwrap();
    let mut state = 0x37ab_759c_5a3d_3e09u64;
    let mut buffer = [0u8; 8192];
    for _ in 0..(21 << 20) / buffer.len() {
        for chunk in buffer.as_chunks_mut::<8>().0 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            chunk.copy_from_slice(&state.to_le_bytes());
        }
        file.write_all(&buffer).unwrap();
    }
    drop(file);
    build.refused(&["20 MiB", "--out"]);
}
