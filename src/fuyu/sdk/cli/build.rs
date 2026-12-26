use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        let path = entry.path();
        if kind.is_dir() {
            sources(&path, files);
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

fn parameters(source: &str, methods: &str, extra: &[&str]) -> String {
    let mut result = String::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        let Some(name) = line.strip_prefix("pub struct ").and_then(|s| s.strip_suffix(" {")) else { continue };
        if !methods.contains(&format!("({name})")) && !extra.contains(&name) {
            continue;
        }
        let fields = lines.by_ref().take_while(|line| *line != "}").filter_map(|line| line.trim().strip_prefix("pub "));
        writeln!(result, "  {name} {{ {} }}", fields.collect::<Vec<_>>().join(" ")).unwrap();
    }
    result
}

fn collect(file: &Path, services: &mut BTreeMap<String, String>) {
    let source = std::fs::read_to_string(file).unwrap();
    let relative = file.strip_prefix("..").unwrap().to_string_lossy().replace('\\', "/");
    let Some((group, module)) = relative.split_once("/src/") else { return };
    let module = module.trim_end_matches(".rs").trim_end_matches("/mod");
    let mut path = format!("fuyu_{}", group.replace('/', "_"));
    if module != "lib" {
        path.push_str("::");
        path.push_str(&module.replace('/', "::"));
    }
    let mut lines = source.lines().map(str::trim).filter(|line| !line.starts_with("//") && !line.is_empty());
    while let Some(line) = lines.next() {
        if !line.ends_with("service! {") {
            continue;
        }
        let body = lines.by_ref().take_while(|line| *line != "}").collect::<Vec<_>>().join(" ");
        let (head, methods) = body.split_once('{').expect("service! trait");
        let (api, id) = head.split_once('=').expect("service! name");
        let contract = api.split_whitespace().next_back().unwrap();
        let id = id.trim().trim_matches('"');
        let mut methods = methods.trim().replace("; ", ";\n  ");
        let (path, contract, fields) = if id == "island/v1" {
            methods = methods.replace(
                "async fn open_window(OpenInstance) -> ();",
                "async fn open_window(OpenWindow) -> ();\n  async fn open_instance(OpenInstance) -> ();",
            );
            let mut fields = parameters(include_str!("../contracts/island/src/lib.rs"), &methods, &[]);
            fields.push_str(&parameters(
                include_str!("../contracts/island/src/windows.rs"), &methods, &["WindowBounds", "WindowInfo"],
            ));
            ("fuyu_contracts_island", "IslandV1", fields)
        } else {
            (path.as_str(), contract, parameters(&source, &methods, &[]))
        };
        let row = format!("Service {{ id: {id:?}, path: {path:?}, contract: {contract:?}, methods: {methods:?}, fields: {fields:?} }}");
        assert!(services.insert(id.to_owned(), row).is_none(), "duplicate service {id}");
    }
}

fn main() {
    let mut services = BTreeMap::new();
    for root in ["../contracts", "../system"] {
        println!("cargo:rerun-if-changed={root}");
        let mut files = Vec::new();
        for package in std::fs::read_dir(root).unwrap() {
            let src = package.unwrap().path().join("src");
            if src.is_dir() {
                sources(&src, &mut files);
            }
        }
        for file in files {
            collect(&file, &mut services);
        }
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let rows = services.into_values().collect::<Vec<_>>().join(",\n");
    std::fs::write(out.join("services.rs"), format!("&[{rows}]")).unwrap();
}
