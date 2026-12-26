#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Frame, Inbound, Out, Outbound, Point, read_batch};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Node, check};
use fuyu_plugin::{Runtime, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{Chunk, Net, NetV1, Request, Validators};
use serde_json::{Value, json};
use weather::civil::{iso_of, minutes_of};
use weather::{CITIES, PAGE, WIDGET, Weather};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const NOW: u64 = 1_800_000_000_000;
pub const LOCAL: &str = "2027-01-15T16:00";
pub const HANGZHOU: &str = "30.2741,120.1551";
pub const MINUTE: u64 = 60_000;

#[derive(Clone)]
pub enum Reply {
    Body(String),
    Status(u16),
    Fail(&'static str),
}

#[derive(Default)]
pub struct Sky {
    routes: Mutex<Vec<(String, Reply)>>,
    asked: Mutex<Vec<Request>>,
}

impl Sky {
    pub fn on(&self, part: &str, reply: Reply) {
        self.routes.lock().unwrap().push((part.to_owned(), reply));
    }

    pub fn body(&self, part: &str, body: &Value) {
        self.on(part, Reply::Body(body.to_string()));
    }

    pub fn offline(&self) {
        self.on("", Reply::Fail("unreachable"));
    }

    pub fn forget(&self) {
        self.asked.lock().unwrap().clear();
    }

    pub fn asked(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }

    pub fn count(&self, part: &str) -> usize {
        self.asked().iter().filter(|request| request.url.contains(part)).count()
    }

    pub fn hosts(&self) -> Vec<String> {
        self.asked().iter().filter_map(|request| request.url.split('/').nth(2).map(str::to_owned)).collect()
    }
}

impl Net for Sky {
    fn request(&self, _caller: Caller, request: Request, out: Out<Chunk>) -> BoxFuture<'_, Result<(), Failure>> {
        let routes = self.routes.lock().unwrap();
        let reply = routes.iter().rfind(|(part, _)| request.url.contains(part)).map(|(_, reply)| reply.clone());
        drop(routes);
        self.asked.lock().unwrap().push(request);
        Box::pin(async move {
            let (status, text) = match reply {
                Some(Reply::Body(text)) => (200, text),
                Some(Reply::Status(status)) => (status, String::new()),
                Some(Reply::Fail(code)) => return Err(Failure::new(code, "made up")),
                None => return Err(Failure::new("unreachable", "no answer was prepared")),
            };
            out.send(&Chunk::Head {
                status,
                url: String::new(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            })?;
            let bytes = text.len() as u64;
            let letters: Vec<char> = text.chars().collect();
            for piece in letters.chunks(20_000) {
                out.send(&Chunk::Text { text: piece.iter().collect() })?;
            }
            out.send(&Chunk::End { bytes })
        })
    }

    fn proxy_for(&self, _caller: Caller, _url: String) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async { Ok(None) })
    }
}

#[derive(Default)]
pub struct World {
    pub net: Arc<Sky>,
    pub timer: Arc<FakeTimer>,
    pub fs: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
}

impl World {
    pub fn sunny() -> Self {
        let world = Self::default();
        world.net.body("/v1/forecast", &open_meteo(24, 7));
        world.net.on("nmc.cn", Reply::Status(503));
        world
    }

    pub fn fake(&self) -> Fake<Weather> {
        Fake::<Weather>::new()
            .manifest(CARGO)
            .at(NOW)
            .utc_offset(480)
            .serve::<NetV1>(self.net.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone())
    }
}

pub fn city(id: &str, name: &str, code: &str) -> Value {
    let (lat, lon) = id.split_once(',').unwrap();
    json!({
        "id": id, "query": name, "name": name, "countryCode": code, "country": if code == "CN" { "中国" } else { "Somewhere" },
        "timezone": "Asia/Shanghai", "latitude": lat.parse::<f64>().unwrap(), "longitude": lon.parse::<f64>().unwrap(),
    })
}

pub fn state(cities: &[Value]) -> Value {
    json!({ "imported": true, "touched": true, "cities": cities, "active": cities.first().map_or("", |city| city["id"].as_str().unwrap()) })
}

pub fn abroad() -> Value {
    state(&[city("48.8566,2.3522", "Paris", "FR")])
}

pub fn open_meteo(hours: i64, days: i64) -> Value {
    let start = minutes_of(LOCAL).unwrap();
    let day = |at: i64| iso_of(start + at * 1_440)[..10].to_owned();
    let each = |count: i64, make: &dyn Fn(i64) -> Value| (0..count).map(make).collect::<Vec<_>>();
    json!({
        "current": {
            "time": LOCAL, "temperature_2m": 8.4, "apparent_temperature": 6.0, "relative_humidity_2m": 55, "weather_code": 2,
            "is_day": 1, "wind_speed_10m": 12.0, "precipitation": 0.0,
        },
        "hourly": {
            "time": each(hours + 16, &|at| json!(iso_of(start + (at - 16) * 60))),
            "temperature_2m": each(hours + 16, &|at| json!(at - 10)),
            "precipitation_probability": each(hours + 16, &|at| json!(if at == 17 { 60 } else { 5 })),
            "weather_code": each(hours + 16, &|_| json!(2)),
            "is_day": each(hours + 16, &|_| json!(1)),
            "wind_speed_10m": each(hours + 16, &|_| json!(10.0)),
            "uv_index": each(hours + 16, &|_| json!(3.2)),
        },
        "daily": {
            "time": each(days, &|at| json!(day(at))),
            "weather_code": each(days, &|at| json!(if at == 1 { 61 } else { 1 })),
            "temperature_2m_max": each(days, &|at| json!(12 + at)),
            "temperature_2m_min": each(days, &|at| json!(at - 2)),
            "precipitation_probability_max": each(days, &|at| json!(if at == 1 { 80 } else { 0 })),
            "sunrise": each(days, &|at| json!(format!("{}T06:55", day(at)))),
            "sunset": each(days, &|at| json!(format!("{}T17:20", day(at)))),
            "uv_index_max": each(days, &|_| json!(4.0)),
        },
        "minutely_15": {
            "time": each(8, &|at| json!(iso_of(start + at * 15))),
            "precipitation": each(8, &|_| json!(0.0)),
        },
    })
}

pub fn due(fake: &mut Fake<Weather>, id: &str) {
    let due = Due { id: id.to_owned(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
}

pub fn settings_now(fake: &mut Fake<Weather>, values: &[(&str, Value)]) {
    let values: BTreeMap<String, Value> = values.iter().map(|(key, value)| ((*key).to_owned(), value.clone())).collect();
    fake.send(Inbound::Settings { values });
}

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

pub fn cities() -> Surface {
    Surface::new(Point::Settings, CITIES)
}

pub fn has(texts: &[String], part: &str) -> bool {
    texts.iter().any(|text| text.contains(part))
}

pub fn render_in_frame(saved: &Value, surface: Surface, width: u32, height: u32) -> Node {
    let mut runtime = Runtime::<Weather>::default();
    runtime.set_clock(NOW);
    let start = Inbound::Start(Box::new(fuyu_plugin::api::Start {
        id: 1,
        protocol: fuyu_plugin::api::PROTOCOL,
        settings: Default::default(),
        state: Some(fuyu_plugin::api::raw(saved).unwrap()),
        memory: None,
        locale: "zh-CN".to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    }));
    let frame = Frame { width, height, dark: true };
    let wire = serde_json::to_vec(&[start, Inbound::Render { id: 2, surface, frame }]).unwrap();
    let node = runtime.turn(read_batch(&wire)).into_iter().find_map(|sent| match sent {
        Outbound::Done { id: 2, body } => Some(serde_json::from_str::<Node>(body.get()).unwrap()),
        _ => None,
    });
    let node = node.unwrap();
    check(&node).unwrap();
    node
}
