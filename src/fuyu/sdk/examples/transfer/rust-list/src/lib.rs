use fuyu_plugin::api::Caller;
use fuyu_plugin::transfer::{self, Kind, Preview, Record, Schema};
use fuyu_plugin::view::{Control, Field, Section, button, column, form, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Fs, FsV1, Put, Read, Rename};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[cfg(all(test, not(target_family = "wasm")))]
mod tests;

const SOURCE: &str = "@birch/rust-list";
const LOCAL: &str = "list-v1.json";
const TEMP: &str = "list-export.tmp";
const SCHEMA: Schema<'static> = Schema::new("todos/v1", 1, &[("title", Kind::Text), ("completed", Kind::Boolean)]);

#[derive(Clone)]
struct Item {
    id: String,
    title: String,
    done: bool,
}

fn project(items: &[Item]) -> Vec<Record> {
    items.iter().map(|item| Record::new(&item.id, json!({
        "title": item.title, "completed": item.done
    }))).collect()
}

fn restore(records: Vec<Record>) -> Result<Vec<Item>, Failure> {
    let bad = || Failure::new(Failure::BAD_PARAMS, "invalid todo");
    records.into_iter().map(|row| Ok(Item {
        id: row.key,
        title: row.body["title"].as_str().ok_or_else(bad)?.to_owned(),
        done: row.body["completed"].as_bool().ok_or_else(bad)?,
    })).collect()
}

async fn read(fs: &dyn Fs, path: String) -> Result<Vec<u8>, Failure> {
    let limit = transfer::MAX_BYTES as u64;
    let request = Read::new(path).with_length(Some(limit + 1)).with_blob(false);
    let file = fs.read(Caller::default(), request).await?;
    if file.size > limit {
        return Err(Failure::new(Failure::TOO_LARGE, "list exceeds size limit"));
    }
    match file.content {
        Content::Bytes(bytes) if file.size == bytes.0.len() as u64 => Ok(bytes.0),
        _ => Err(Failure::new(Failure::BAD_RESULT, "incomplete file")),
    }
}

async fn load(fs: &dyn Fs) -> Result<Vec<Item>, Failure> {
    match read(fs, LOCAL.into()).await {
        Ok(bytes) => restore(transfer::decode(&bytes, &[SCHEMA])?.records),
        Err(e) if e.is(Failure::NOT_FOUND) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

async fn write(fs: &dyn Fs, path: &str, bytes: Vec<u8>) -> Result<(), Failure> {
    fs.write(Caller::default(), Put::new(path.into(), Content::Bytes(Bytes::new(bytes)))).await
}

async fn export(fs: &dyn Fs, folder: String, name: String, items: Vec<Record>) -> Result<String, Failure> {
    write(fs, TEMP, transfer::encode(&SCHEMA, SOURCE, &items)?).await?;
    let target = format!("{}/{name}", folder.trim_end_matches('/'));
    fs.rename(Caller::default(), Rename::new(TEMP.into(), target).with_replace(false)).await?;
    Ok(name)
}

struct Pending {
    items: Vec<Item>,
    bytes: Vec<u8>,
}

#[derive(Default, Serialize, Deserialize)]
struct List {
    #[serde(skip)]
    items: Vec<Item>,
    #[serde(skip)]
    pending: Option<Pending>,
    #[serde(skip)]
    ticket: u32,
    #[serde(skip)]
    busy: bool,
    #[serde(skip)]
    blocked: bool,
    #[serde(skip)]
    message: String,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Pick,
    Confirm(u32),
    Cancel,
    Reload,
    #[serde(skip)]
    Loaded(Result<Vec<Item>, Failure>),
    #[serde(skip)]
    Checked(Result<Preview, Failure>),
    #[serde(skip)]
    Saved(Result<Vec<Item>, Failure>),
    #[serde(skip)]
    Exported(Result<String, Failure>),
}

impl List {
    fn stage(&mut self, plan: Preview, env: &Env) -> Result<(), Failure> {
        self.message = env.tf("summary", &[
            ("source", &plan.source), ("new", &plan.new_count),
            ("same", &plan.unchanged), ("conflicts", &plan.conflicts.len()),
        ]);
        if !plan.conflicts.is_empty() {
            self.message.push('\n');
            self.message.push_str(env.t("conflict"));
        } else if !plan.additions.is_empty() {
            let mut items = self.items.clone();
            items.extend(restore(plan.additions)?);
            let bytes = transfer::encode(&SCHEMA, SOURCE, &project(&items))?;
            self.ticket += 1;
            self.pending = Some(Pending { items, bytes });
        }
        Ok(())
    }
}

impl Plugin for List {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.busy = true;
        let fs = cx.service::<FsV1>();
        cx.run(async move { load(fs.as_ref()).await }, Act::Loaded);
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        if self.busy {
            return text(env.t("busy")).into();
        }
        if self.blocked {
            return column([Node::from(text(env.t("blocked"))), button(env.t("retry")).on(Act::Reload).into()]).into();
        }
        let mut nodes = vec![Node::from(text(env.tf("count", &[("n", &self.items.len())])))];
        if let Some(first) = self.items.first() {
            nodes.push(text(&first.title).lines(1).into());
        }
        if !self.message.is_empty() {
            nodes.push(text(&self.message).into());
        }
        if let Some(next) = &self.pending {
            if let Some(item) = next.items.get(self.items.len()) {
                nodes.push(text(env.tf("first", &[("title", &item.title)])).lines(2).into());
            }
            nodes.push(button(env.t("confirm")).on(Act::Confirm(self.ticket)).into());
            nodes.push(button(env.t("cancel")).on(Act::Cancel).into());
        } else {
            let fields = vec![
                Field::new("file", env.t("preview"), Control::path(String::new(), false)),
                Field::new("folder", env.t("export"), Control::path(String::new(), true)),
            ];
            nodes.push(env.node_or(form([Section::new(fields)]).on(Act::Pick), || text(env.t("unsupported")).into()));
        }
        column(nodes).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Pick if !self.busy && !self.blocked && self.pending.is_none() => {
                let Some(path) = cx.value::<String>().filter(|s| !s.is_empty()) else { return };
                let path = if cx.system() == "windows" { path.replace('\\', "/") } else { path };
                let fs = cx.service::<FsV1>();
                let records = project(&self.items);
                match cx.row() {
                    Some("file") => cx.run(async move {
                        let bytes = read(fs.as_ref(), path).await?;
                        transfer::preview(&bytes, &[SCHEMA], &records)
                    }, Act::Checked),
                    Some("folder") => {
                        let name = format!("todos-{}.json", cx.now_ms());
                        cx.run(async move { export(fs.as_ref(), path, name, records).await }, Act::Exported);
                    }
                    _ => return,
                }
                self.busy = true;
            }
            Act::Checked(result) => {
                self.busy = false;
                if let Err(error) = result.and_then(|plan| self.stage(plan, cx)) {
                    let key = match error.code.as_str() {
                        Failure::UNSUPPORTED => "version",
                        Failure::TOO_LARGE => "large",
                        _ => "invalid",
                    };
                    self.message = cx.t(key).into();
                }
            }
            Act::Cancel if self.pending.is_some() => {
                self.pending = None;
                self.message.clear();
            }
            Act::Confirm(ticket) if ticket == self.ticket => {
                let Some(next) = self.pending.take() else { return };
                self.busy = true;
                let fs = cx.service::<FsV1>();
                cx.run(async move {
                    write(fs.as_ref(), LOCAL, next.bytes).await?;
                    Ok(next.items)
                }, Act::Saved);
            }
            Act::Loaded(result) => {
                self.busy = false;
                self.blocked = result.is_err();
                if let Ok(items) = result {
                    self.items = items;
                    self.message.clear();
                }
            }
            Act::Saved(result) => {
                self.busy = false;
                self.blocked = result.is_err();
                if let Ok(items) = result {
                    self.items = items;
                    self.message = cx.t("saved").into();
                }
            }
            Act::Exported(result) => {
                self.busy = false;
                self.message = match result {
                    Ok(name) => cx.tf("exported", &[("name", &name)]),
                    Err(_) => cx.t("failed").into(),
                };
            }
            Act::Reload if self.blocked && !self.busy => self.start(cx),
            _ => {}
        }
    }
}

fuyu_plugin::export!(List);
