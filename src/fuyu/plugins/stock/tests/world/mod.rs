use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{Frame, Inbound, Outbound, Point, read_batch};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Node, check};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use stock::{PAGE, SETTINGS, Stock, WIDGET};

pub const CARGO: &str = include_str!("../../Cargo.toml");

#[allow(dead_code)]
pub struct World {
    pub net: Arc<FakeNet>,
    pub timer: Arc<FakeTimer>,
    pub fs: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
    pub island: Arc<FakeIsland>,
}

#[allow(dead_code)]
impl World {
    pub fn new() -> Self {
        Self {
            net: Arc::new(FakeNet::default()),
            timer: Arc::new(FakeTimer::default()),
            fs: Arc::new(FakeFs::default()),
            legacy: Arc::new(FakeLegacy::default()),
            island: Arc::new(FakeIsland::default()),
        }
    }

    pub fn fake(&self) -> Fake<Stock> {
        Fake::<Stock>::new()
            .manifest(CARGO)
            .at(1_800_000_000_000)
            .utc_offset(480)
            .serve::<NetV1>(self.net.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<IslandV1>(self.island.clone())
    }

    pub fn answer_ok(&self, body: impl Into<String>) {
        let text = body.into();
        let bytes = text.len() as u64;
        self.net.answer(vec![
            Chunk::Head {
                status: 200,
                url: String::new(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            },
            Chunk::Text { text },
            Chunk::End { bytes },
        ]);
    }

    pub fn answer_status(&self, status: u16) {
        self.net.answer(vec![
            Chunk::Head {
                status,
                url: String::new(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            },
            Chunk::End { bytes: 0 },
        ]);
    }
}

#[allow(dead_code)]
pub fn page() -> Surface {
    Surface::page(PAGE)
}

#[allow(dead_code)]
pub fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET)
}

#[allow(dead_code)]
pub fn settings() -> Surface {
    Surface::new(Point::Settings, SETTINGS)
}

#[allow(dead_code)]
pub fn render_in_frame(saved: &serde_json::Value, locale: &str, surface: Surface, frame: Frame) -> Node {
    let mut runtime = fuyu_plugin::Runtime::<Stock>::default();
    runtime.set_clock(1_800_000_000_000);
    let start = Inbound::Start(Box::new(fuyu_plugin::api::Start {
        id: 1,
        protocol: fuyu_plugin::api::PROTOCOL,
        settings: Default::default(),
        state: Some(fuyu_plugin::api::raw(saved).expect("raw state")),
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    }));
    let wire = serde_json::to_vec(&[start, Inbound::Render { id: 2, surface, frame }]).expect("wire");
    let out = runtime.turn(read_batch(&wire));
    let node = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(serde_json::from_str::<Node>(body.get()).expect("node")),
            _ => None,
        })
        .expect("rendered node");
    check(&node).expect("valid view tree");
    node
}
