use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use app_system_base::Result;
use fuyu_system_machine::sysinfo::{
    DedicatedGpu, GpuAdapter, GpuEngine, GpuRequest, GpuSource,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

use super::{
    counters::{Counters, ENGINES, MEMORY},
    nvidia::Nvidia,
    text_of,
};

const FRESH: Duration = Duration::from_millis(400);
const SHORT_SAMPLE: Duration = Duration::from_millis(200);

#[derive(Default)]
pub(super) struct Graphics {
    counters: Option<Counters>,
    tried: bool,
    collected: Option<Instant>,
    last: Option<GpuSource>,
    last_request: Option<GpuRequest>,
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
        let now = Instant::now();
        let recent = self.collected.is_some_and(|at| now.duration_since(at) < FRESH);
        if recent
            && let Some(last) = self.last.as_mut()
            && let Some(last_request) = self.last_request.as_mut()
        {
            if needs_nvidia_refresh(*last_request, request)
                && let Some(nvidia) = &self.nvidia
            {
                let merged = GpuRequest::new()
                    .with_detail(last_request.detail || request.detail)
                    .with_memory(last_request.memory || request.memory);
                last.nvidia = nvidia.read(merged);
                *last_request = merged;
            }
            return Ok(shaped(last, request));
        }
        if still_pending(self.counters.is_some(), self.last.is_some(), self.collected, now) {
            let mut source = GpuSource::new()
                .with_nvidia(self.nvidia.as_ref().and_then(|card| card.read(request)));
            source.pending = true;
            return Ok(source);
        }
        let mut source = GpuSource::new()
            .with_nvidia(self.nvidia.as_ref().and_then(|card| card.read(request)));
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
        self.last_request = Some(request);
        Ok(source)
    }
}

pub(super) fn needs_nvidia_refresh(last: GpuRequest, ask: GpuRequest) -> bool {
    (ask.detail && !last.detail) || (ask.memory && !last.memory)
}

pub(super) fn still_pending(
    has_counters: bool,
    has_last: bool,
    collected: Option<Instant>,
    now: Instant,
) -> bool {
    has_counters
        && !has_last
        && collected.is_some_and(|at| now.duration_since(at) < SHORT_SAMPLE)
}

pub(super) fn shaped(source: &GpuSource, request: GpuRequest) -> GpuSource {
    let mut out = source.clone();
    if let Some(card) = out.nvidia.take() {
        let card = trim_nvidia(card, request);
        out.nvidia = (card != DedicatedGpu::default()).then_some(card);
    }
    out
}

fn trim_nvidia(mut card: DedicatedGpu, request: GpuRequest) -> DedicatedGpu {
    if !request.detail {
        card.name = None;
        card.power_w = None;
    }
    if !request.memory {
        card.memory_used_bytes = None;
        card.memory_total_bytes = None;
    }
    card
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
    real.map(|(id, engines)| GpuAdapter::new()
        .with_id(id.to_owned())
        .with_name(card_name(cards, id).cloned().flatten())
        .with_memory_used_bytes(memory
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(id))
            .map(|(_, bytes)| bytes.max(0.0) as u64))
        .with_engines(engines
            .into_values()
            .map(|(kind, percent)| GpuEngine::new().with_kind(kind.to_owned()).with_percent(percent.min(100.0)))
            .collect()))
    .collect()
}
