use std::path::{Path, PathBuf};
use std::process::Command;

use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::Failed;

const KEY_ENV: &str = "FUYU_PLUGIN_SIGNING_KEY";
const PKCS8: [u8; 16] = [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
const BEGIN: &str = "-----BEGIN PRIVATE KEY-----";
const END: &str = "-----END PRIVATE KEY-----";
const COMMIT: &str = "fuyu-plugin-commit/2";

#[derive(Debug, Default)]
pub struct Signing {
    pub dir: PathBuf,
    pub commit: Option<String>,
    pub repository: Option<String>,
    pub key: Option<PathBuf>,
}

struct Subject {
    id: String,
    version: String,
    repository: String,
    commit: String,
    runtime: &'static str,
}

pub fn keygen(file: Option<&Path>) -> Result<(PathBuf, Value), Failed> {
    let file = file.map_or_else(default_file, |file| Ok(file.to_owned()))?;
    if file.exists() {
        return Err(Failed(format!("已经有钥匙了，换钥匙会让用户逐个确认更新 / a key already exists: {}", file.display())));
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|error| Failed(error.to_string()))?;
    if let Some(folder) = file.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)?;
    }
    store(&file, &pem(&seed))?;
    Ok((file, public(&SigningKey::from_bytes(&seed))))
}

pub fn sign(order: &Signing) -> Result<Value, Failed> {
    let subject = subject(order)?;
    let key = load(order.key.as_deref())?;
    Ok(submission(&subject, &key))
}

fn submission(subject: &Subject, key: &SigningKey) -> Value {
    let author = public(key);
    let signature = STANDARD.encode(key.sign(subject.text().as_bytes()).to_bytes());
    let id = author["keyId"].clone();
    json!({
        "name": subject.id,
        "authorKeys": [author],
        "versions": [{
            "version": subject.version,
            "runtime": subject.runtime,
            "repository": subject.repository,
            "commit": subject.commit,
            "authorSignature": { "keyId": id, "signature": signature },
        }],
    })
}

impl Subject {
    fn text(&self) -> String {
        [COMMIT, &self.id, &self.version, &self.repository, &self.commit, self.runtime].join("\n")
    }
}

fn public(key: &SigningKey) -> Value {
    let raw = key.verifying_key().to_bytes();
    let id: String = Sha256::digest(raw).iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    json!({ "keyId": id, "publicKey": STANDARD.encode(raw) })
}

fn pem(seed: &[u8; 32]) -> String {
    let der = [&PKCS8[..], seed].concat();
    format!("{BEGIN}\n{}\n{END}\n", STANDARD.encode(der))
}

fn parse(text: &str) -> Option<SigningKey> {
    let body: String = text.trim().strip_prefix(BEGIN)?.strip_suffix(END)?.split_whitespace().collect();
    let der = STANDARD.decode(body).ok()?;
    let seed: [u8; 32] = der.strip_prefix(&PKCS8[..])?.try_into().ok()?;
    Some(SigningKey::from_bytes(&seed))
}

fn default_file() -> Result<PathBuf, Failed> {
    let home = std::env::home_dir().ok_or_else(|| Failed("找不到用户目录，用 --key 指定钥匙文件 / no home directory, pass --key".into()))?;
    Ok(home.join(".fuyu-plugin").join("signing.key"))
}

fn load(file: Option<&Path>) -> Result<SigningKey, Failed> {
    let written = std::env::var(KEY_ENV).ok().filter(|text| !text.trim().is_empty());
    let (text, source) = match (file, written) {
        (None, Some(text)) => (text, format!("${KEY_ENV}")),
        (file, _) => {
            let file = file.map_or_else(default_file, |file| Ok(file.to_owned()))?;
            let stored = std::fs::read_to_string(&file)
                .map_err(|error| Failed(format!("读不到钥匙，先跑 fuyu plugin keygen / cannot read the key {}: {error}", file.display())))?;
            (open(stored.trim())?, file.display().to_string())
        }
    };
    parse(&text).ok_or_else(|| Failed(format!("不是 Ed25519 私钥 / not an Ed25519 private key: {source}")))
}

#[cfg(not(windows))]
fn store(file: &Path, text: &str) -> Result<(), Failed> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?;
    made.write_all(text.as_bytes())?;
    Ok(())
}

#[cfg(not(windows))]
fn open(stored: &str) -> Result<String, Failed> {
    Ok(stored.to_owned())
}

#[cfg(windows)]
fn store(file: &Path, text: &str) -> Result<(), Failed> {
    use std::io::Write;
    let sealed = dpapi("Protect", text.as_bytes())?;
    let mut made = std::fs::OpenOptions::new().write(true).create_new(true).open(file)?;
    made.write_all(STANDARD.encode(sealed).as_bytes())?;
    Ok(())
}

#[cfg(windows)]
fn open(stored: &str) -> Result<String, Failed> {
    if stored.starts_with(BEGIN) {
        return Ok(stored.to_owned());
    }
    let sealed = STANDARD.decode(stored).map_err(|error| Failed(error.to_string()))?;
    String::from_utf8(dpapi("Unprotect", &sealed)?).map_err(|error| Failed(error.to_string()))
}

#[cfg(windows)]
fn dpapi(mode: &str, input: &[u8]) -> Result<Vec<u8>, Failed> {
    let script = format!(
        "$ErrorActionPreference='Stop';Add-Type -AssemblyName System.Security;\
         $data=[Convert]::FromBase64String($env:FUYU_DPAPI_INPUT);\
         [Console]::Out.Write([Convert]::ToBase64String([Security.Cryptography.ProtectedData]::{mode}($data,$null,'CurrentUser')))"
    );
    let done = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("FUYU_DPAPI_INPUT", STANDARD.encode(input))
        .env_remove("PSModulePath")
        .output()?;
    if !done.status.success() {
        return Err(Failed(format!("系统加密失败，换成生成钥匙的 Windows 账户，或设 {KEY_ENV} / DPAPI {mode} failed")));
    }
    STANDARD.decode(String::from_utf8_lossy(&done.stdout).trim()).map_err(|error| Failed(error.to_string()))
}

fn git(dir: &Path, args: &[&str]) -> Result<String, Failed> {
    let done = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !done.status.success() {
        return Err(Failed(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
}

fn subject(order: &Signing) -> Result<Subject, Failed> {
    let rev = order.commit.as_deref().unwrap_or("HEAD");
    let commit = git(&order.dir, &["rev-parse", "--verify", "--end-of-options", &format!("{rev}^{{commit}}")])?;
    let prefix = git(&order.dir, &["rev-parse", "--show-prefix"])?;
    let read = |path: &str| git(&order.dir, &["show", &format!("{commit}:{path}")]);
    let (id, version, written, runtime) = if let Ok(text) = read(&format!("{prefix}Cargo.toml")) {
        let (id, version, repository) = rust_fields(&text, &prefix, &read)?;
        (id, version, repository, "rust")
    } else {
        let text = read(&format!("{prefix}package.json"))
            .map_err(|_| Failed("这个提交里没有 Cargo.toml 或 package.json / the commit has no plugin manifest".into()))?;
        let package: Value = serde_json::from_str(&text)?;
        let repository = package["repository"].as_str().or_else(|| package["repository"]["url"].as_str());
        let field = |key: &str| package[key].as_str().map(str::to_owned).ok_or_else(|| missing(key));
        (field("name")?, field("version")?, repository.map(str::to_owned), "node")
    };
    let written = order.repository.clone().or(written).ok_or_else(|| missing("repository"))?;
    let (owner, repository) = github(&written)
        .ok_or_else(|| Failed(format!("市场只收 GitHub 仓库 / the market only takes GitHub repositories: {written}")))?;
    let scope = id.strip_prefix('@').and_then(|rest| rest.split_once('/')).map(|(scope, _)| scope);
    if !scope.is_some_and(|scope| scope.eq_ignore_ascii_case(&owner)) {
        return Err(Failed(format!("id 要写成 @仓库主人/名字 / the id must be @{}/name: {id}", owner.to_lowercase())));
    }
    Ok(Subject { id, version, repository, commit, runtime })
}

type RustFields = (String, String, Option<String>);

fn rust_fields(text: &str, prefix: &str, read: &dyn Fn(&str) -> Result<String, Failed>) -> Result<RustFields, Failed> {
    let own: toml::Table = toml::from_str(text).map_err(|error| Failed(error.to_string()))?;
    let package = own.get("package").ok_or_else(|| missing("[package]"))?;
    let id = package
        .get("metadata")
        .and_then(|metadata| metadata.get("fuyu"))
        .and_then(|fuyu| fuyu.get("id"))
        .and_then(toml::Value::as_str)
        .ok_or_else(|| missing("package.metadata.fuyu.id"))?;
    let field = |key: &str| -> Option<String> {
        let written = package.get(key)?;
        if let Some(text) = written.as_str() {
            return Some(text.to_owned());
        }
        written.get("workspace")?.as_bool().filter(|inherits| *inherits)?;
        inherited(key, prefix, read)
    };
    Ok((id.to_owned(), field("version").ok_or_else(|| missing("version"))?, field("repository")))
}

fn inherited(key: &str, prefix: &str, read: &dyn Fn(&str) -> Result<String, Failed>) -> Option<String> {
    let parts: Vec<&str> = prefix.split_terminator('/').collect();
    (0..=parts.len()).rev().find_map(|depth| {
        let folder: String = parts[..depth].iter().map(|part| format!("{part}/")).collect();
        let table: toml::Table = toml::from_str(&read(&format!("{folder}Cargo.toml")).ok()?).ok()?;
        table.get("workspace")?.get("package")?.get(key)?.as_str().map(str::to_owned)
    })
}

fn missing(what: &str) -> Failed {
    Failed(format!("这个提交的清单缺 {what} / the manifest at that commit has no {what}"))
}

fn github(written: &str) -> Option<(String, String)> {
    let rest = ["git+https://github.com/", "https://github.com/", "ssh://git@github.com/", "git@github.com:", "github:"]
        .iter()
        .find_map(|start| written.strip_prefix(start))?;
    let rest = rest.trim_end_matches('/');
    let (owner, name) = rest.strip_suffix(".git").unwrap_or(rest).split_once('/')?;
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
    (plain(owner) && plain(name)).then(|| (owner.to_owned(), format!("https://github.com/{owner}/{name}")))
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signature, Verifier};

    use super::*;

    #[test]
    fn a_stored_key_signs_what_the_market_checks() {
        let key = parse(&pem(&[7; 32])).unwrap();
        let subject = Subject {
            id: "@someone/clock".into(),
            version: "1.2.0".into(),
            repository: "https://github.com/someone/clock".into(),
            commit: "a".repeat(40),
            runtime: "node",
        };
        let made = submission(&subject, &key);
        let written = made["versions"][0]["authorSignature"]["signature"].as_str().unwrap();
        let signature = Signature::from_slice(&STANDARD.decode(written).unwrap()).unwrap();
        let checked = format!("fuyu-plugin-commit/2\n@someone/clock\n1.2.0\nhttps://github.com/someone/clock\n{}\nnode", "a".repeat(40));
        key.verifying_key().verify(checked.as_bytes(), &signature).unwrap();
        assert_eq!(made["authorKeys"][0]["keyId"], made["versions"][0]["authorSignature"]["keyId"]);
    }

    #[test]
    fn repositories_are_written_one_way() {
        for written in ["github:Some/clock", "git+https://github.com/Some/clock.git", "git@github.com:Some/clock"] {
            assert_eq!(github(written).unwrap().1, "https://github.com/Some/clock");
        }
        assert!(github("https://gitlab.com/some/clock").is_none());
    }
}
