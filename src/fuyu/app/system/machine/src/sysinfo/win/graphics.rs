use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use app_system_base::Result;
use fuyu_system_machine::sysinfo::{GpuAdapter, GpuEngine, GpuRequest, GpuSource};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

use super::{
    counters::{Counters, ENGINES, MEMORY},
    nvidia::Nvidia,
    text_of,
};

const FRESH: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct Graphics {
    counters: Option<Counters>,
    tried: bool,
    collected: Option<Instant>,
    last: Option<GpuSource>,
    cards: Vec<(String, Option<String>)>,
    nvidia: Option<Nvidia>,
}

impl Graphics {
    pub(super) fn read(&mut self, request: GpuRequest) -> Result<GpuSource> {
        if !self.tried {
            self.tried = true;
            self.counters = Counters::open(&[ENGINES, MEMORY])
                .or_else(|_| Counters::open(&[ENGINES]))
                .ok();
            self.cards = cards();
            self.nvidia = Nvidia::open();
        }
        let recent = self.collected.is_some_and(|at| at.elapsed() < FRESH);
        if let Some(last) = self.last.as_ref().filter(|_| recent) {
            return Ok(last.clone());
        }
        let mut source = GpuSource {
            nvidia: self.nvidia.as_ref().and_then(|card| card.read(request)),
            ..GpuSource::default()
        };
        if let Some(counters) = &self.counters {
            if self.collected.is_none() {
                source.pending = counters.collect().is_ok();
                self.collected = Some(Instant::now());
                return Ok(source);
            }
            counters.collect()?;
            self.collected = Some(Instant::now());
            source.adapters = adapters(&counters.values(0), &counters.values(1), &self.cards);
        }
        self.last = Some(source.clone());
        Ok(source)
    }
}

fn cards() -> Vec<(String, Option<String>)> {
    let mut all = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return all;
    };
    for at in 0.. {
        let Ok(card) = (unsafe { factory.EnumAdapters1(at) }) else {
            break;
        };
        let Ok(about) = (unsafe { card.GetDesc1() }) else {
            continue;
        };
        let luid = about.AdapterLuid;
        let id = format!("luid_0x{:08X}_0x{:08X}", luid.HighPart, luid.LowPart).to_lowercase();
        let software = about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
        all.push((id, (!software).then(|| text_of(&about.Description))));
    }
    all
}

struct Engine<'a> {
    card: &'a str,
    engine: &'a str,
    kind: &'a str,
}

fn engine_of(name: &str) -> Option<Engine<'_>> {
    let at = name.find("luid_")?;
    let rest = &name[at..];
    let (card, engine) = rest.split_at(rest.find("_eng_")?);
    let kind = engine.split_once("_engtype_").map_or("", |(_, kind)| kind);
    Some(Engine { card, engine, kind })
}

fn card_name<'a>(cards: &'a [(String, Option<String>)], id: &str) -> Option<&'a Option<String>> {
    let id = id.to_lowercase();
    cards
        .iter()
        .find(|(luid, _)| id.starts_with(luid))
        .map(|(_, name)| name)
}

pub(super) fn adapters(
    engines: &[(String, f64)],
    memory: &[(String, f64)],
    cards: &[(String, Option<String>)],
) -> Vec<GpuAdapter> {
    let mut all: BTreeMap<&str, BTreeMap<&str, (&str, f64)>> = BTreeMap::new();
    for (name, percent) in engines {
        let Some(found) = engine_of(name) else {
            continue;
        };
        let card = all.entry(found.card).or_default();
        card.entry(found.engine).or_insert((found.kind, 0.0)).1 += percent.max(0.0);
    }
    let real = all
        .into_iter()
        .filter(|(id, _)| card_name(cards, id) != Some(&None));
    real.map(|(id, engines)| GpuAdapter {
        id: id.to_owned(),
        name: card_name(cards, id).cloned().flatten(),
        memory_used_bytes: memory
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(id))
            .map(|(_, bytes)| bytes.max(0.0) as u64),
        engines: engines
            .into_values()
            .map(|(kind, percent)| GpuEngine {
                kind: kind.to_owned(),
                percent: percent.min(100.0),
            })
            .collect(),
    })
    .collect()
}
