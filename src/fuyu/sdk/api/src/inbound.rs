//! 读主程序发来的消息。手写是为了小：派生出来的读法给每个结构体各编一份，插件的 `.wasm` 要多几十 KB。

use serde::{Deserialize, Deserializer, de::DeserializeOwned, de::Error};
use serde_json::value::RawValue;

use crate::message::{Inbound, Start, UserAct};
use crate::surface::{Frame, ViewFrame};
use crate::small_map::SmallMap;
use crate::view::Action;

struct Fields(SmallMap<String, Box<RawValue>>);

impl Fields {
    fn of(body: &RawValue) -> Option<Self> {
        serde_json::from_str(body.get()).ok().map(Self)
    }

    fn need<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_str(self.0.get(key)?.get()).ok()
    }

    fn value(&self, key: &str) -> Option<Option<serde_json::Value>> {
        self.0.get(key).map(|raw| serde_json::from_str(raw.get())).transpose().ok()
    }

    fn take(&mut self, key: &str) -> Option<Box<RawValue>> {
        self.0.remove(key)
    }

    fn or_default<T: DeserializeOwned + Default>(&self, key: &str) -> Option<T> {
        if self.0.get(key).is_some() { self.need(key) } else { Some(T::default()) }
    }
}

fn start(mut fields: Fields) -> Option<Start> {
    Some(Start {
        id: fields.need("id")?,
        protocol: fields.need("protocol")?,
        settings: fields.need("settings")?,
        state: fields.take("state").filter(|state| state.get() != "null"),
        memory: fields.take("memory").filter(|memory| memory.get() != "null"),
        locale: fields.need("locale")?,
        utc_offset_min: fields.need("utc_offset_min")?,
        data_dir: fields.need("data_dir")?,
        system: fields.or_default("system")?,
        view_nodes: fields.or_default("view_nodes")?,
        view_features: fields.or_default("view_features")?,
    })
}

fn user_act(body: &RawValue) -> Option<UserAct> {
    let fields = Fields::of(body)?;
    Some(UserAct {
        action: Action::new(fields.need("action")?),
        list: fields.or_default("list")?,
        row: fields.or_default("row")?,
        value: fields.value("value")?,
    })
}

fn frame(body: &RawValue) -> Option<ViewFrame> {
    let fields = Fields::of(body)?;
    let area = Frame { width: fields.need("width")?, height: fields.need("height")?, dark: fields.need("dark")? };
    Some(ViewFrame { area, widget: fields.or_default("widget")? })
}

fn read(kind: &str, body: &RawValue) -> Option<Inbound> {
    let mut f = Fields::of(body)?;
    Some(match kind {
        "start" => Inbound::Start(Box::new(start(f)?)),
        "call" => Inbound::Call { id: f.need("id")?, service: f.need("service")?, method: f.need("method")?, body: f.take("body")?, caller: f.or_default("caller")? },
        "done" => Inbound::Done { id: f.need("id")?, body: f.take("body")? },
        "failed" => Inbound::Failed { id: f.need("id")?, failure: f.need("failure")? },
        "part" => Inbound::Part { id: f.need("id")?, body: f.take("body")? },
        "cancel" => Inbound::Cancel { id: f.need("id")? },
        "signal" => Inbound::Signal { watch: f.need("watch")?, seq: f.need("seq")?, body: f.take("body")? },
        "watch-failed" => Inbound::WatchFailed { watch: f.need("watch")?, failure: f.need("failure")?, retrying: f.need("retrying")? },
        "gap" => Inbound::Gap { watch: f.need("watch")?, from: f.need("from")?, to: f.need("to")? },
        "render" => {
            let (id, surface, frame) = (f.need("id")?, f.need("surface")?, frame(&f.take("frame")?)?);
            if frame.widget.is_some() {
                Inbound::RenderWidget { id, surface, frame }
            } else {
                Inbound::Render { id, surface, frame: frame.area }
            }
        }
        "drive" => Inbound::Drive { name: f.need("name")?, value: f.need("value")?, final_value: f.need("final_value")? },
        "rows" => Inbound::Rows { id: f.need("id")?, surface: f.need("surface")?, list: f.need("list")?, from: f.need("from")?, to: f.need("to")? },
        "act" => Inbound::Act { seq: f.or_default("seq")?, surface: f.need("surface")?, act: user_act(&f.take("act")?)? },
        "visible" => Inbound::Visible { surface: f.need("surface")?, visible: f.need("visible")? },
        "delivery" => Inbound::Delivery { surface: f.need("surface")?, revision: f.need("revision")?, state: f.need("state")? },
        "closed" => Inbound::Closed { surface: f.need("surface")?, why: f.need("why")? },
        "settings" => Inbound::Settings { values: f.need("values")? },
        "command" => Inbound::Command { id: f.need("id")?, command: f.need("command")?, input: f.value("input")? },
        "stop" => Inbound::Stop { id: f.need("id")? },
        "saved" => Inbound::Saved { saved: f.need("saved")? },
        _ => return None,
    })
}

impl<'de> Deserialize<'de> for Inbound {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut outer = SmallMap::<String, Box<RawValue>>::deserialize(deserializer)?.into_entries().into_iter();
        let (Some((kind, body)), None) = (outer.next(), outer.next()) else {
            return Err(D::Error::custom("not one message"));
        };
        read(&kind, &body).ok_or_else(|| D::Error::custom(kind))
    }
}
