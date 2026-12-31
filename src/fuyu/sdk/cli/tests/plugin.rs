use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    drop(std::fs::remove_dir_all(&dir));
    dir
}

fn plugin() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fuyu"));
    command.arg("plugin").env("CARGO", Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-cargo")).env_remove("CARGO_TARGET_DIR");
    command
}

fn generate(name: &str, template: &str) -> PathBuf {
    let dir = scratch(name);
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output = plugin().arg("new").arg(&dir).args(["--template", template, "--sdk"]).arg(sdk).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    dir
}

fn report(output: Output, status: i32) -> Value {
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn check(dir: &Path, status: i32) -> Value {
    report(plugin().arg("check").arg(dir).arg("--json").output().unwrap(), status)
}

#[test]
fn all_templates_make_checkable_projects_with_a_test_and_the_requested_contract() {
    for name in ["basic", "page", "settings", "command", "service", "agent"] {
        let dir = generate(&format!("example-{name}"), name);
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        let package: Value = toml::from_str(&cargo).unwrap();
        let fields = &package["package"]["metadata"]["fuyu"];
        if name == "agent" {
            assert_eq!(fields["part_of"], "@fuyu/agents");
            assert!(fields.get("points").is_none());
        } else {
            assert_eq!(fields["points"][0]["kind"], "island.page/v2");
        }
        assert_eq!(fields["id"], format!("@me/example-{name}"));
        assert_eq!(std::fs::read_dir(dir.join("tests")).unwrap().count(), 1);
        match name {
            "settings" => assert_eq!(fields["settings"][0]["kind"], "toggle"),
            "command" => assert_eq!(fields["commands"][0]["id"], "add"),
            "service" => {
                assert_eq!(fields["uses"][0], "timer/v1");
                let base = package["dependencies"]["fuyu-system-base"]["path"].as_str().unwrap();
                assert!(Path::new(base).join("Cargo.toml").is_file());
            }
            _ => {}
        }
        let checked = check(&dir, 0);
        assert_eq!(checked["errors"], serde_json::json!([]));
        assert!(checked["wasm_bytes"].is_null());
    }
    let dir = scratch("unknown-template");
    let output = plugin().arg("new").arg(&dir).args(["--template", "missing"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!dir.exists());
}

#[test]
fn check_collects_independent_errors_with_real_source_lines_and_fixes_without_cargo() {
    let dir = generate("broken-example", "basic");
    let path = dir.join("Cargo.toml");
    let mut cargo = std::fs::read_to_string(&path).unwrap()
        .replace("@me/broken-example", "@Me/wrong")
        .replace("island.page/v2", "missing.page/v3");
    cargo.push_str("\nuses = [\n  \"timer/v1\",\n  \"missing/v1\",\n]\nprovides = [\"typo/v1\"]\n");
    std::fs::write(&path, &cargo).unwrap();
    std::fs::remove_file(dir.join("assets/icon.svg")).unwrap();
    std::fs::write(dir.join("text/en.toml"), "[page]\nhello = \"Hello\"\nmissing = \"Missing\"\n").unwrap();
    let result = check(&dir, 1);
    let errors = result["errors"].as_array().unwrap();
    for needle in ["@Me/wrong", "missing.page/v3", "missing/v1", "typo/v1", "assets/icon.svg"] {
        let line = cargo.lines().position(|line| line.contains(needle)).unwrap() + 1;
        assert!(errors.iter().any(|e| e["file"] == path.to_string_lossy().as_ref() && e["line"] == line && e["message"].as_str().unwrap().contains(needle)), "{result}");
    }
    assert!(errors.iter().any(|e| e["line"] == 3 && e["message"].as_str().unwrap().contains("page.missing")));
    assert!(errors.iter().all(|e| !e["fix"].as_str().unwrap().is_empty()));
    let output = plugin().arg("check").arg(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("en.toml:3:"));
}

#[test]
fn check_reports_bad_toml_missing_files_and_existing_wasm_only() {
    let dir = generate("syntax-example", "page");
    let wasm = dir.join("plugin.wasm");
    let file = std::fs::File::create(&wasm).unwrap();
    file.set_len(1024 * 1024).unwrap();
    let size = check(&dir, 0);
    assert_eq!(size["wasm_bytes"], 1024 * 1024);
    assert_eq!(size["warnings"].as_array().unwrap().len(), 1);
    file.set_len(1024 * 1024 + 1).unwrap();
    drop(file);
    std::fs::remove_file(dir.join("text/zh.toml")).unwrap();
    let result = check(&dir, 1);
    let errors = result["errors"].as_array().unwrap();
    assert!(errors.iter().any(|e| e["file"] == wasm.to_string_lossy().as_ref()));
    assert!(errors.iter().any(|e| e["file"].as_str().unwrap().ends_with("zh.toml")));
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = @oops\n").unwrap();
    let broken = check(&dir, 1);
    assert_eq!(broken["errors"][0]["line"], 2);
}

#[test]
fn docs_lists_contracts_and_explains_calls_and_points_offline() {
    let read = |args: &[&str]| {
        let output = plugin().arg("docs").args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let all = read(&[]);
    for id in ["timer/v1", "island/v1", "commands/v1", "island.page/v2"] {
        assert!(all.lines().any(|line| line == id), "{id}");
    }
    let timer = read(&["timer"]);
    for detail in ["TimerV1", "after(After)", "now(()) -> Now", "event due", "cx.service::<TimerV1>()"] {
        assert!(timer.contains(detail), "{timer}");
    }
    assert!(read(&["island/v1"]).contains("page: String"));
    let page = read(&["island.page/v2"]);
    assert!(page.contains("view(") && page.contains("surface: &Surface") && page.contains("points = ["));
    assert!(read(&["island.banner/v2"]).contains("banner(&mut self"));
    assert_eq!(plugin().args(["docs", "missing/v9"]).output().unwrap().status.code(), Some(1));
}

#[test]
fn build_reports_a_missing_compiler_as_a_failure() {
    let dir = generate("build-example", "basic");
    let output = plugin().arg("build").arg(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
    assert!(!dir.join("plugin.wasm").exists());
}

#[test]
fn check_reads_inherited_fields_and_packaged_manifests_without_source_texts() {
    let root = scratch("workspace-example");
    let dir = root.join("plugins").join("sample");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[workspace]\n[workspace.package]\nversion = \"2.0.0\"\nlicense = \"MIT\"\n").unwrap();
    fuyu_command::scaffold(&dir, "me", &fuyu_command::Sdk::Workspace).unwrap();
    let path = dir.join("Cargo.toml");
    let source = std::fs::read_to_string(&path).unwrap()
        .replace("version = \"0.1.0\"", "version.workspace = true")
        .replace("license = \"AGPL-3.0-only\"", "license.workspace = true");
    std::fs::write(path, &source).unwrap();
    let out = root.join("target/fuyu/sample");
    std::fs::create_dir_all(out.join("assets")).unwrap();
    std::fs::write(out.join("plugin.wasm"), b"wasm").unwrap();
    assert_eq!(check(&dir, 0)["wasm_bytes"], 4);
    let mut package: Value = toml::from_str(&source).unwrap();
    package["package"]["version"] = "2.0.0".into();
    package["package"]["license"] = "MIT".into();
    let manifest = fuyu_command::manifest_of(&package["package"]).unwrap();
    std::fs::write(out.join("plugin.toml"), fuyu_command::to_toml(&manifest).unwrap()).unwrap();
    std::fs::copy(dir.join("assets/icon.svg"), out.join("assets/icon.svg")).unwrap();
    assert_eq!(check(&out, 0)["wasm_bytes"], 4);
    let large = dir.join("assets/big.bin");
    std::fs::File::create(&large).unwrap().set_len(100 << 20).unwrap();
    let result = check(&dir, 1);
    assert!(result["errors"].as_array().unwrap().iter().any(|e| e["message"].as_str().unwrap().contains("100 MB")));
}

#[test]
fn build_and_dev_reject_the_source_folder_as_output_before_invoking_cargo() {
    let dir = generate("separate-output", "page");
    for command in ["build", "dev"] {
        let mut child = plugin().arg(command).arg(&dir).arg("--out").arg(&dir).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{command} started watching its own output");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("--out"));
        assert!(dir.join("assets/icon.svg").is_file());
    }
}

#[test]
fn check_rejects_bad_runtime_and_reports_nested_settings_and_command_fields() {
    let dir = generate("bad-fields", "settings");
    let path = dir.join("Cargo.toml");
    let mut cargo = std::fs::read_to_string(&path).unwrap().replace("default = true", "default = true, show_if = { key = \"absent\" }");
    cargo.push_str("\ncommands = [\n  { id = \"open\", title = { zh = \"开\", en = \"Open\" }, opens_files = [\"txt\"] },\n]\n");
    std::fs::write(&path, &cargo).unwrap();
    let result = check(&dir, 1);
    for needle in ["show_if", "opens_files"] {
        let line = cargo.lines().position(|line| line.contains(needle)).unwrap() + 1;
        assert!(result["errors"].as_array().unwrap().iter().any(|e| e["line"] == line && e["message"].as_str().unwrap().contains(needle)), "{result}");
    }
    let cargo = cargo.replace("runtime = \"rust\"", "runtime = \"other\"");
    let line = cargo.lines().position(|line| line.contains("runtime = \"other\"")).unwrap() + 1;
    std::fs::write(&path, &cargo).unwrap();
    let result = check(&dir, 1);
    assert!(result["errors"].as_array().unwrap().iter().any(|e| {
        let message = e["message"].as_str().unwrap();
        e["line"] == line && message.contains("runtime") && message.contains("other")
    }), "{result}");
}
