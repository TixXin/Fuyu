use std::path::{Path, PathBuf};

use crate::Failed;

pub enum Sdk {
    Workspace,
    Path(PathBuf),
    Version(String),
    Repository,
}

struct Template {
    code: &'static str,
    test: &'static str,
    zh: &'static str,
    en: &'static str,
    metadata: &'static str,
    behavior: &'static str,
}

fn template(name: &str) -> Result<Template, Failed> {
    Ok(match name {
        "page" => Template {
            code: include_str!("../template/lib.rs.tmpl"),
            test: include_str!("../template/page.rs.tmpl"),
            zh: include_str!("../template/zh.toml.tmpl"),
            en: include_str!("../template/en.toml.tmpl"),
            metadata: "",
            behavior: "页面上能加一、清零，重启后数还在",
        },
        "basic" => Template {
            code: include_str!("../../templates/basic/lib.rs.tmpl"),
            test: include_str!("../../templates/basic/test.rs.tmpl"),
            zh: "[page]\nhello = \"你好\"\n",
            en: "[page]\nhello = \"Hello\"\n",
            metadata: "",
            behavior: "页面按当前语言打招呼",
        },
        "settings" => Template {
            code: include_str!("../../templates/settings/lib.rs.tmpl"),
            test: include_str!("../../templates/settings/test.rs.tmpl"),
            zh: "[page]\nhello = \"你好\"\nformal = \"您好\"\n",
            en: "[page]\nhello = \"Hi\"\nformal = \"Hello\"\n",
            metadata: include_str!("../../templates/settings/metadata.toml.tmpl"),
            behavior: "切换敬语开关后页面上的问候跟着变",
        },
        "service" => Template {
            code: include_str!("../../templates/service/lib.rs.tmpl"),
            test: include_str!("../../templates/service/test.rs.tmpl"),
            zh: "[page]\noffset = \"与 UTC 相差的分钟数\"\nunknown = \"还没读到时区\"\n",
            en: "[page]\noffset = \"UTC offset in minutes\"\nunknown = \"Time zone unavailable\"\n",
            metadata: include_str!("../../templates/service/metadata.toml.tmpl"),
            behavior: "启动时从定时服务读出本地与 UTC 相差的分钟数",
        },
        "command" => Template {
            code: include_str!("../../templates/command/lib.rs.tmpl"),
            test: include_str!("../../templates/command/test.rs.tmpl"),
            zh: "[page]\ncounted = \"数到\"\n",
            en: "[page]\ncounted = \"Counted\"\n",
            metadata: include_str!("../../templates/command/metadata.toml.tmpl"),
            behavior: "执行加一命令后页面上的数字增加一",
        },
        "agent" => Template {
            code: include_str!("../../templates/agent/lib.rs.tmpl"),
            test: include_str!("../../templates/agent/test.rs.tmpl"),
            zh: include_str!("../../templates/agent/zh.toml.tmpl"),
            en: include_str!("../../templates/agent/en.toml.tmpl"),
            metadata: include_str!("../../templates/agent/metadata.toml.tmpl"),
            behavior: "在「AI 会话」的代理接入里点接上后，会话和审批出现在岛上",
        },
        _ => return Err(Failed(format!("未知模板 / unknown template: {name}. basic | page | settings | service | command | agent"))),
    })
}

pub(crate) fn slug(part: &str) -> bool {
    part.len() <= 64
        && part.starts_with(|c: char| c.is_ascii_alphanumeric())
        && part.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !matches!(part, "con" | "prn" | "aux" | "nul")
        && !(part.len() == 4 && (part.starts_with("com") || part.starts_with("lpt")) && part.ends_with(|c: char| c.is_ascii_digit()))
}

pub fn scaffold(dir: &Path, author: &str, sdk: &Sdk) -> Result<(), Failed> {
    scaffold_with(dir, author, sdk, "page")
}

pub fn scaffold_with(dir: &Path, author: &str, sdk: &Sdk, choice: &str) -> Result<(), Failed> {
    let sample = template(choice)?;
    let name = dir.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    if !slug(name) || !name.starts_with(|c: char| c.is_ascii_lowercase()) || !slug(author) {
        return Err(Failed(format!("请用小写字母开头的短名，只含小写字母、数字、连字符 / bad plugin id: @{author}/{name}")));
    }
    if dir.join("Cargo.toml").exists() {
        return Err(Failed(format!("{} 已经有插件了 / already a package", dir.display())));
    }
    let fill = |text: &str| {
        text.replace("{{name}}", name).replace("{{crate}}", &name.replace('-', "_")).replace("{{author}}", author).replace("{{behavior}}", sample.behavior)
    };
    let files = [
        ("src/lib.rs", sample.code),
        ("tests/page.rs", sample.test),
        ("text/zh.toml", sample.zh),
        ("text/en.toml", sample.en),
        ("assets/icon.svg", include_str!("../template/icon.svg.tmpl")),
        ("README.md", include_str!("../template/README.md.tmpl")),
        ("CHANGELOG.md", include_str!("../template/CHANGELOG.md.tmpl")),
        ("CHECKLIST.md", include_str!("../template/CHECKLIST.md.tmpl")),
        ("GUIDE.md", include_str!("../../GUIDE.md")),
        ("AGENTS.md", include_str!("../template/agents.md.tmpl")),
        (".gitignore", "target/\n.nsh/\n"),
    ];
    for (path, text) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, fill(text))?;
    }
    let cargo = package_toml(sdk, choice);
    std::fs::write(dir.join("Cargo.toml"), fill(&format!("{cargo}{}", sample.metadata)))?;
    Ok(())
}

fn dependency(sdk: &Sdk, name: &str, folder: &str) -> String {
    match sdk {
        Sdk::Workspace => format!("{name}.workspace = true"),
        Sdk::Path(path) => format!("{name} = {{ path = {} }}", toml::Value::String(path.join(folder).to_string_lossy().replace('\\', "/"))),
        Sdk::Version(version) => format!("{name} = \"{version}\""),
        Sdk::Repository => format!("{name} = {{ git = \"https://github.com/TixXin/fuyu\" }}"),
    }
}

fn package_toml(sdk: &Sdk, choice: &str) -> String {
    let (head, tail) = match sdk {
        Sdk::Workspace => (
            "edition.workspace = true\nlicense = \"AGPL-3.0-only\"\nrepository.workspace = true\npublish = false\n\n[lints]\nworkspace = true\n",
            "serde.workspace = true\n",
        ),
        _ => ("edition = \"2024\"\nlicense = \"MIT\"\npublish = false\n", "serde = { version = \"1\", features = [\"derive\"] }\n\n[workspace]\n"),
    };
    let mut dependencies = dependency(sdk, "fuyu-plugin", "plugin");
    let more: &[(&str, &str)] = match choice {
        "service" => &[("fuyu-system-base", "system/base")],
        "agent" => &[("fuyu-libs-agents", "libs/agents")],
        _ => &[],
    };
    for (name, folder) in more {
        dependencies.push('\n');
        dependencies.push_str(&dependency(sdk, name, folder));
    }
    let about = include_str!("../template/metadata.toml.tmpl");
    let about = if choice == "agent" {
        let from = about.find("points = [").unwrap_or(about.len());
        about[..from].replace("[\"tools\"]", "[\"ai\"]")
    } else {
        about.to_owned()
    };
    format!(
        "[package]\nname = \"{{{{name}}}}\"\nversion = \"0.1.0\"\n{head}\n[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\n{dependencies}\n{tail}\n{about}"
    )
}
