use std::path::{Path, PathBuf};

use crate::Failed;

pub enum Sdk {
    Workspace,
    Path(PathBuf),
    Version(String),
}

const FILES: [(&str, &str); 11] = [
    ("src/lib.rs", include_str!("../template/lib.rs.tmpl")),
    ("tests/page.rs", include_str!("../template/page.rs.tmpl")),
    ("text/zh.toml", include_str!("../template/zh.toml.tmpl")),
    ("text/en.toml", include_str!("../template/en.toml.tmpl")),
    ("assets/icon.svg", include_str!("../template/icon.svg.tmpl")),
    ("README.md", include_str!("../template/README.md.tmpl")),
    ("CHANGELOG.md", include_str!("../template/CHANGELOG.md.tmpl")),
    ("CHECKLIST.md", include_str!("../template/CHECKLIST.md.tmpl")),
    ("GUIDE.md", include_str!("../../GUIDE.md")),
    ("AGENTS.md", include_str!("../template/agents.md.tmpl")),
    (".gitignore", "target/\n"),
];

pub fn scaffold(dir: &Path, author: &str, sdk: &Sdk) -> Result<(), Failed> {
    let name = dir.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    let good = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && name.starts_with(|c: char| c.is_ascii_lowercase());
    if !good {
        return Err(Failed(format!("文件夹名要用小写字母开头，只含小写字母、数字、连字符 / bad plugin name: {name}")));
    }
    if dir.join("Cargo.toml").exists() {
        return Err(Failed(format!("{} 已经有插件了 / already a package", dir.display())));
    }
    let fill = |text: &str| text.replace("{{name}}", name).replace("{{crate}}", &name.replace('-', "_")).replace("{{author}}", author);
    for (path, text) in FILES {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, fill(text))?;
    }
    std::fs::write(dir.join("Cargo.toml"), fill(&package_toml(sdk)))?;
    Ok(())
}

fn package_toml(sdk: &Sdk) -> String {
    let (head, dependency) = match sdk {
        Sdk::Workspace => (
            "version = \"0.1.0\"\nedition.workspace = true\nlicense = \"AGPL-3.0-only\"\nrepository.workspace = true\npublish = false\n\n[lints]\nworkspace = true\n",
            "fuyu-plugin.workspace = true".to_owned(),
        ),
        Sdk::Path(path) => (
            "version = \"0.1.0\"\nedition = \"2024\"\nlicense = \"MIT\"\npublish = false\n",
            format!("fuyu-plugin = {{ path = {} }}", toml::Value::String(path.join("plugin").to_string_lossy().replace('\\', "/"))),
        ),
        Sdk::Version(version) => (
            "version = \"0.1.0\"\nedition = \"2024\"\nlicense = \"MIT\"\npublish = false\n",
            format!("fuyu-plugin = \"{version}\""),
        ),
    };
    let own_workspace = if matches!(sdk, Sdk::Workspace) { "" } else { "\n[workspace]\n" };
    format!(
        "[package]\nname = \"{{{{name}}}}\"\n{head}\n[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n\n[dependencies]\n{dependency}\nserde = {{ version = \"1\", features = [\"derive\"] }}\n{own_workspace}\n{}",
        include_str!("../template/metadata.toml.tmpl")
    )
}
