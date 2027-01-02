use fuyu_api::Point;

use crate::Failed;

mod menu;
mod settings;

struct Service {
    id: &'static str,
    path: &'static str,
    contract: &'static str,
    methods: &'static str,
    fields: &'static str,
}

const SERVICES: &[Service] = include!(concat!(env!("OUT_DIR"), "/services.rs"));

pub(crate) fn known_service(id: &str) -> bool {
    SERVICES.iter().any(|service| service.id == id)
}

fn example(service: &Service) -> String {
    let contract = service.contract;
    let methods = service.methods.lines().map(str::trim);
    let first = methods.min_by_key(|line| (!line.starts_with("async fn "), !line.contains("(())"))).unwrap_or_default();
    let Some((head, _)) = first.split_once(" -> ") else { return format!("let service = cx.service::<{contract}>();") };
    let call = head.split_once("fn ").or_else(|| head.split_once(' ')).map_or(head, |(_, rest)| rest);
    let (name, param) = call.split_once('(').map_or((call, "()"), |(name, ty)| (name, ty.strip_suffix(')').unwrap_or(ty)));
    let (input, request) = if param == "()" { (String::new(), "()") } else { (format!(", request: {param}"), "request") };
    let body = if first.starts_with("event ") || first.starts_with("state ") {
        format!("cx.watch({contract}::{name}(), {request}, Act::Received);")
    } else {
        let method = format!("service.{name}(fuyu_plugin::api::Caller::default(), {request}");
        let task = if first.starts_with("stream fn ") {
            format!("let (out, parts) = fuyu_plugin::collect();\n        {method}, out).await?;\n        parts.take()")
        } else {
            format!("{method}).await")
        };
        format!("let service = cx.service::<{contract}>();\n    cx.run(async move {{\n        {task}\n    }}, Act::Done);")
    };
    format!("fn example(cx: &mut fuyu_plugin::Cx<Act>{input}) {{\n    {body}\n}}")
}

const ISLAND_EXAMPLE: &str = r#"points = [{ kind = "plugin-window/v1", id = "doc", title = { zh = "文档", en = "Document" } }]

Rust 插件 / Rust plugin · fuyu_contracts_island::Island
use fuyu_contracts_island::*;
use fuyu_plugin::api::Caller;

动作类型 / Act variants:
Listed(Result<Vec<WindowInfo>, fuyu_plugin::Failure>), Changed(WindowInfo)

启动时订阅 / In start:
cx.watch(IslandV1::window_changed(), (), Act::Changed);

用户点击后打开两份 / On user click:
let island = cx.service::<IslandV1>();
cx.run(async move {
    island.open_window(Caller::default(), OpenWindow::new("doc".into())).await?;
    let second = OpenInstance { window: "doc".into(), instance: Some("two".into()), at: None };
    island.open_instance(Caller::default(), second).await?;
    island.windows(Caller::default(), ()).await
}, Act::Listed);

其他请求 / Other requests:
Open::new().with_page("main".into())
Settings::new()
Hold::new("main".into(), true)
Stay::new(true)
UpdateWindow { id: "doc#two".into(), visible: Some(false), ..Default::default() }
CloseWindow::new("doc#two".into())
PageMessage::new("doc".into(), serde_json::json!({ "ok": true }))

Node 插件两种都用 open_window / Node plugins use open_window for both
import { IslandV1 } from '@fuyu-app/plugin'

启动时订阅 / In start:
cx.onDispose(cx.watch(IslandV1.events.window_changed, null, info => ({ changed: info })))

用户点击后打开两份 / On user click:
const island = cx.service(IslandV1)
async function openBoth() {
  await island.open_window({ window: 'doc' })
  await island.open_window({ window: 'doc', instance: 'two' })
  return island.windows()
}
cx.run(openBoth(), listed => ({ listed }), error => ({ error: String(error) }))

异步函数里，更新用 id，关闭用 window / In an async function, update by id or close by window:
await island.update_window({ id: 'doc#two', visible: false })
await island.close_window({ window: 'doc#two' })
await island.send_to_page({ window: 'doc', data: { ok: true } })
完整示例 / Full example: sdk/examples/window-control"#;

fn describe(service: &Service) -> String {
    let Service { id, path, contract, methods, fields } = service;
    let header = format!("{id}  {path}::{contract}");
    let manifest = format!("例子 / example:\nuses = [\"{id}\"]");
    if service.id == "island/v1" {
        return format!("{header}\nRust 方法和字段 / Rust methods and fields\n  {methods}\n{fields}{manifest}\n{ISLAND_EXAMPLE}\n\n{}", menu::HELP);
    }
    format!("{header}\n  {methods}\n{fields}{manifest}\n\nuse {path}::*;\n{}", example(service))
}

fn point_docs(point: Point) -> String {
    let id = point.name();
    let cx = include_str!("../../plugin/src/cx.rs");
    let marker = format!("self.put(Surface::new(Point::{point:?},");
    let method = cx.split_once(&marker).and_then(|(before, _)| before.rsplit_once("pub fn "));
    let mut extra = "";
    let mut command = String::new();
    let method = match method {
        Some((_, after)) => format!("Cx::{}", after.split('{').next().unwrap_or_default().trim()),
        None => {
            let plugin = include_str!("../../plugin/src/lib.rs");
            let signature = match point {
                Point::SideDock => {
                    extra = ", command = \"open\"";
                    command = "\ncommands = [{ id = \"open\", title = { zh = \"打开\", en = \"Open\" } }]".into();
                    "fn command("
                }
                Point::Window => {
                    extra = ", window = \"popup\"";
                    "fn view("
                }
                _ => "fn view(",
            };
            let line = plugin.lines().find(|line| line.trim_start().starts_with(signature)).unwrap_or_default();
            let signature = line.split('{').next().unwrap_or_default().trim().trim_start_matches("fn ");
            format!("Plugin::{signature}")
        }
    };
    if point == Point::Settings {
        return format!("{id}  Point::{point:?}\n  {method}\n{}", settings::HELP);
    }
    let more = if point == Point::Window {
        format!("\n窗口服务 / Window service: fuyu plugin docs island/v1\n\n{}", menu::HELP)
    } else {
        String::new()
    };
    format!("{id}  Point::{point:?}\n  {method}\n例子 / example:\npoints = [{{ kind = \"{id}\", id = \"main\", title = {{ zh = \"示例\", en = \"Demo\" }}{extra} }}]{command}{more}")
}

pub fn docs(name: Option<&str>) -> Result<String, Failed> {
    let Some(name) = name else {
        let services = SERVICES.iter().map(|service| service.id).collect::<Vec<_>>().join("\n");
        let points = Point::ALL.iter().map(|point| point.name()).collect::<Vec<_>>().join("\n");
        return Ok(format!("服务 / services\n{services}\n\n接入点 / points\n{points}"));
    };
    let matches = |id: &str| id == name || id.rsplit_once("/v").is_some_and(|(base, _)| base == name);
    let mut found = SERVICES.iter().filter(|s| {
        matches(s.id) || s.contract == name || (s.id == "island/v1" && matches!(
            name, "Island" | "Messages" | "fuyu_contracts_island::Island" | "fuyu_contracts_island::IslandV1"
        ))
    }).map(describe).collect::<Vec<_>>();
    found.extend(Point::ALL.iter().copied().filter(|point| matches(point.name())).map(point_docs));
    if found.is_empty() {
        return Err(Failed(format!("找不到服务或接入点 / unknown service or point: {name}\nfuyu plugin docs")));
    }
    Ok(found.join("\n\n"))
}
