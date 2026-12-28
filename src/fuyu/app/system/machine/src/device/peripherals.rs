use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    subscription::Subscription,
};
use fuyu_system_machine::device::{Peripheral, PeripheralKind};

use super::Sensors;

const FRESH: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_secs(if cfg!(windows) { 10 } else { 30 });

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub key: String,
    pub name: String,
    pub kind: PeripheralKind,
    pub percent: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
}

impl Found {
    pub fn merge(&mut self, other: Found) {
        if self.name.is_empty() {
            self.name = other.name;
        }
        if self.kind == PeripheralKind::Other {
            self.kind = other.kind;
        }
        self.percent = self.percent.or(other.percent);
        self.left = self.left.or(other.left);
        self.right = self.right.or(other.right);
        self.case = self.case.or(other.case);
    }
}

#[derive(Default)]
struct Kept {
    last: Option<(Instant, Vec<Peripheral>)>,
    ids: HashMap<String, usize>,
}

impl Kept {
    fn list(&mut self, found: Vec<Found>) -> Vec<Peripheral> {
        let mut devices = BTreeMap::<String, Found>::new();
        for one in found {
            match devices.get_mut(&one.key) {
                Some(known) => known.merge(one),
                None => {
                    devices.insert(one.key.clone(), one);
                }
            }
        }
        let mut list: Vec<(usize, Found)> = devices
            .into_values()
            .map(|one| {
                let next = self.ids.len() + 1;
                (*self.ids.entry(one.key.clone()).or_insert(next), one)
            })
            .collect();
        list.sort_by_cached_key(|(id, one)| (one.name.to_lowercase(), *id));
        list.into_iter()
            .map(|(id, one)| {
                Peripheral::new()
                    .with_id(format!("p{id}"))
                    .with_name(shown_name(one.name))
                    .with_kind(one.kind)
                    .with_percent(charge(one.percent))
                    .with_left_percent(charge(one.left))
                    .with_right_percent(charge(one.right))
                    .with_case_percent(charge(one.case))
            })
            .collect()
    }
}

#[derive(Default)]
pub struct Shelf(Mutex<Kept>);

impl Shelf {
    pub fn read(&self, sensors: &dyn Sensors) -> Result<Vec<Peripheral>> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, list)) = &kept.last
            && at.elapsed() < FRESH
        {
            return Ok(list.clone());
        }
        let found = sensors.peripherals()?;
        let list = kept.list(found);
        kept.last = Some((Instant::now(), list.clone()));
        Ok(list)
    }
}

pub fn watch(sensors: Arc<dyn Sensors>, shelf: Arc<Shelf>, out: Out<Vec<Peripheral>>) -> Flow {
    hold(move || {
        let latest = Latest::new(out);
        let (stop, stopped) = mpsc::channel::<()>();
        thread::Builder::new()
            .name("fuyu-peripherals".into())
            .spawn(move || {
                loop {
                    latest.publish_with(|| shelf.read(sensors.as_ref()).ok());
                    if stopped.recv_timeout(EVERY) != Err(mpsc::RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || drop(stop)))
    })
}

fn charge(percent: Option<u8>) -> Option<u8> {
    percent.filter(|percent| *percent <= 100)
}

fn shown_name(name: String) -> String {
    let address = |word: &str| {
        let digits: String = word.chars().filter(|c| !matches!(c, ':' | '-')).collect();
        digits.len() == 12 && digits.chars().all(|c| c.is_ascii_hexdigit())
    };
    if name.split([' ', '(', ')', '_']).any(address) {
        String::new()
    } else {
        name
    }
}
