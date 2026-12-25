use crate::services::{Fs, Net, Process, Text};
use std::{collections::BTreeMap, fmt, sync::Arc};

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Entry, Kind, Read, Stat, State, Status};
use fuyu_system_machine::process::{Output, Run};

const CHUNK: u64 = 4 * 1024 * 1024;
const KEPT_ENV: [&str; 14] = [
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "HTTPS_PROXY",
    "XDG_CONFIG_HOME",
    "SYSTEMROOT",
    "ANTHROPIC_BASE_URL",
    "DSH_HOME",
    "DSH_DESKTOP_NEXT_HOME",
    "WORKBUDDY_CONFIG_DIR",
];

#[derive(Clone)]
pub struct Host {
    pub fs: Arc<dyn Fs>,
    pub net: Arc<dyn Net>,
    pub process: Arc<dyn Process>,
    pub parser: Arc<dyn Text>,
}

impl Host {
    pub async fn scratch(&self, facts: &Facts) -> String {
        let folder = join(&facts.data, "cli");
        let made = fuyu_system_data::fs::At { path: folder.clone() };
        let _ = self.fs.create_dir(Caller::default(), made).await;
        folder
    }

    pub async fn stat(&self, path: &str) -> Option<Status> {
        let asked = Stat {
            paths: vec![path.to_owned()],
        };
        let found = self.fs.stat(Caller::default(), asked).await.ok()?;
        found
            .into_iter()
            .next()
            .filter(|status| status.state == State::Present)
    }

    pub async fn is_file(&self, path: &str) -> bool {
        self.stat(path)
            .await
            .is_some_and(|status| status.kind != Some(Kind::Dir))
    }

    pub async fn is_dir(&self, path: &str) -> bool {
        self.stat(path)
            .await
            .is_some_and(|status| status.kind == Some(Kind::Dir))
    }

    pub async fn list(&self, path: &str) -> Vec<Entry> {
        let listed = self
            .fs
            .list(
                Caller::default(),
                At {
                    path: path.to_owned(),
                },
            )
            .await;
        listed.map(|listing| listing.entries).unwrap_or_default()
    }

    pub async fn bytes(&self, path: &str, offset: u64, length: Option<u64>) -> Option<Vec<u8>> {
        let asked = Read {
            path: path.to_owned(),
            offset,
            length,
            blob: false,
        };
        match self.fs.read(Caller::default(), asked).await.ok()?.content {
            Content::Bytes(bytes) => Some(bytes.0),
            Content::Text(text) => Some(text.into_bytes()),
            Content::Blob(_) => None,
        }
    }

    pub async fn text(&self, path: &str, limit: u64) -> Option<String> {
        let size = self.stat(path).await?.size;
        if size > limit {
            return None;
        }
        let mut all = Vec::new();
        loop {
            let part = self.bytes(path, all.len() as u64, Some(CHUNK)).await?;
            let short = (part.len() as u64) < CHUNK;
            all.extend(part);
            if short || all.len() as u64 >= size {
                break;
            }
        }
        let all = all
            .strip_prefix(b"\xef\xbb\xbf")
            .map(<[u8]>::to_vec)
            .unwrap_or(all);
        String::from_utf8(all).ok()
    }

    pub async fn run(&self, run: Run) -> Option<Output> {
        self.process.run(Caller::default(), run).await.ok()
    }
}

#[derive(Clone)]
pub struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Secret {
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        let printable = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_graphic());
        printable.then(|| Self(text.to_owned()))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn header(&self, name: &str, prefix: &str) -> (String, String) {
        (name.to_owned(), format!("{prefix}{}", self.0))
    }

    pub fn bearer(&self) -> (String, String) {
        self.header("Authorization", "Bearer ")
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

#[derive(Clone, Default)]
pub struct EnvSecrets {
    pub anthropic_auth_token: Option<Secret>,
    pub anthropic_api_key: Option<Secret>,
}

impl fmt::Debug for EnvSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnvSecrets").finish_non_exhaustive()
    }
}

pub fn slashes(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    let trimmed = path.trim_end_matches('/');
    if trimmed.ends_with(':') || trimmed.is_empty() {
        path
    } else {
        trimmed.to_owned()
    }
}

pub fn join(folder: &str, rest: &str) -> String {
    format!("{}/{rest}", folder.trim_end_matches('/'))
}

fn absolute(path: &str) -> bool {
    path.starts_with('/') || path.get(1..3) == Some(":/")
}

#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub home: String,
    pub temp: String,
    pub data: String,
    pub mac: bool,
    pub env: BTreeMap<String, String>,
    pub secrets: EnvSecrets,
    pub system_proxy: Option<String>,
}

impl Facts {
    pub fn var(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
    }

    pub fn anthropic_token(&self) -> Option<&Secret> {
        self.secrets
            .anthropic_auth_token
            .as_ref()
            .or(self.secrets.anthropic_api_key.as_ref())
    }

    pub fn proxy(&self, setting: &str) -> Option<String> {
        if !setting.trim().is_empty() {
            return proxy_url(setting);
        }
        self.var("HTTPS_PROXY").and_then(proxy_url)
            .or_else(|| self.system_proxy.clone())
    }

    pub fn folder(&self, setting: &str, variable: &str, under_home: &str) -> String {
        if !setting.trim().is_empty() {
            return slashes(setting);
        }
        let from_env = self
            .var(variable)
            .map(|value| match variable {
                "CLAUDE_CONFIG_DIR" => value
                    .split(',')
                    .map(str::trim)
                    .find(|part| !part.is_empty())
                    .unwrap_or_default(),
                _ => value,
            })
            .map(slashes)
            .filter(|path| absolute(path));
        from_env.unwrap_or_else(|| join(&self.home, under_home))
    }

    pub fn expand(&self, path: &str) -> Option<String> {
        let path = path.trim();
        let mut expanded = String::new();
        let mut rest = match path.strip_prefix('~') {
            Some(after) if after.is_empty() || after.starts_with(['/', '\\']) => {
                expanded.push_str(&self.home);
                after
            }
            _ => path,
        };
        while let Some(start) = rest.find("${") {
            let end = rest[start..].find('}')? + start;
            expanded.push_str(&rest[..start]);
            expanded.push_str(self.var(&rest[start + 2..end].to_ascii_uppercase())?);
            rest = &rest[end + 1..];
        }
        expanded.push_str(rest);
        Some(slashes(&expanded)).filter(|path| absolute(path))
    }
}

fn kept(name: &str, value: &str) -> Option<String> {
    let upper = name.to_ascii_uppercase();
    if upper == "ANTHROPIC_BASE_URL" && value.contains('@') {
        return None;
    }
    KEPT_ENV.contains(&upper.as_str()).then_some(upper)
}

fn collect_env<I>(pairs: I) -> (BTreeMap<String, String>, EnvSecrets)
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut env = BTreeMap::new();
    let mut secrets = EnvSecrets::default();
    for (name, value) in pairs {
        let upper = name.to_ascii_uppercase();
        if upper == "ANTHROPIC_AUTH_TOKEN" {
            secrets.anthropic_auth_token = Secret::new(&value);
        } else if upper == "ANTHROPIC_API_KEY" {
            secrets.anthropic_api_key = Secret::new(&value);
        } else if let Some(key) = kept(&name, &value) {
            env.insert(key, value);
        }
    }
    (env, secrets)
}

pub fn unusable_proxy(setting: &str) -> bool {
    !setting.trim().is_empty() && proxy_url(setting).is_none()
}

pub fn proxy_url(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('/');
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    match text.split_once("://") {
        None => Some(format!("http://{text}")),
        Some((scheme, _))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            Some(text.to_owned())
        }
        Some(_) => None,
    }
}

pub fn windows_proxy(listing: &str) -> Option<String> {
    let value = |name: &str| {
        listing.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == name).then(|| words.nth(1)).flatten()
        })
    };
    if value("ProxyEnable")? != "0x1" {
        return None;
    }
    let server = value("ProxyServer")?;
    if !server.contains('=') {
        return proxy_url(server);
    }
    let of = |kind: &str| {
        server
            .split(';')
            .find_map(|part| part.trim().strip_prefix(kind))
    };
    of("https=").or_else(|| of("http=")).and_then(proxy_url)
}

pub fn mac_proxy(listing: &str) -> Option<String> {
    let value = |name: &str| {
        listing.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == name).then(|| value.trim().to_owned())
        })
    };
    ["HTTPS", "HTTP"].into_iter().find_map(|kind| {
        if value(&format!("{kind}Enable"))? != "1" {
            return None;
        }
        let host = value(&format!("{kind}Proxy"))?;
        let port = value(&format!("{kind}Port"))?;
        proxy_url(&format!("{host}:{port}"))
    })
}

fn asked(program: &str, args: &[&str]) -> Run {
    Run {
        program: program.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        timeout_ms: Some(10_000),
        ..Run::default()
    }
}

pub async fn gather(host: Host, mac: bool, data: String) -> Facts {
    let known = host
        .fs
        .known_dirs(Caller::default(), ())
        .await
        .unwrap_or_default();
    let (env, secrets) = if mac {
        let env = host
            .process
            .login_env(Caller::default(), ())
            .await
            .unwrap_or_default();
        collect_env(env)
    } else {
        let printed = host
            .run(asked("cmd", &["/d", "/c", "set"]))
            .await
            .map(|output| output.stdout);
        let lines = printed.unwrap_or_default();
        collect_env(
            lines
                .lines()
                .filter_map(|line| line.split_once('='))
                .map(|(name, value)| (name.to_owned(), value.to_owned())),
        )
    };
    let listing = if mac {
        asked("/usr/sbin/scutil", &["--proxy"])
    } else {
        asked(
            "reg",
            &[
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            ],
        )
    };
    let listing = host
        .run(listing)
        .await
        .map(|output| output.stdout)
        .unwrap_or_default();
    Facts {
        home: known.home.as_deref().map(slashes).unwrap_or_default(),
        temp: known.temp.as_deref().map(slashes).unwrap_or_default(),
        data: slashes(&data),
        mac,
        env,
        secrets,
        system_proxy: if mac {
            mac_proxy(&listing)
        } else {
            windows_proxy(&listing)
        },
    }
}
