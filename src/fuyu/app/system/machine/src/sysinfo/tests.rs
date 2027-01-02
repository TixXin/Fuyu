use std::sync::atomic::{AtomicUsize, Ordering};

use app_system_base::flow::{Heard, begin};

use super::*;

#[derive(Default)]
struct Made {
    asked: AtomicUsize,
    cards: Mutex<Vec<Vec<Card>>>,
    tasks: Mutex<Vec<Vec<Task>>>,
    report: Arc<Mutex<Option<Report>>>,
}

impl Meter for Made {
    fn about(&self) -> About {
        About {
            cpu_model: "Made up".into(),
            hostname: "desk".into(),
        }
    }

    fn uptime_sec(&self) -> u64 {
        90
    }

    fn cores(&self) -> Result<Vec<Core>> {
        let at = self.asked.fetch_add(1, Ordering::SeqCst) as u64;
        Ok(vec![
            Core {
                busy: at * 25,
                total: at * 100,
            },
            Core {
                busy: at * 75,
                total: at * 100,
            },
        ])
    }

    fn memory(&self, used: bool) -> Result<Memory> {
        Ok(Memory {
            used: used.then_some(4),
            total: 16,
        })
    }

    fn cards(&self) -> Result<Vec<Card>> {
        Ok(lock(&self.cards).remove(0))
    }

    fn cpu_temperature(&self) -> CpuTemperature {
        CpuTemperature::new().with_sensor_c(Some(50.0)).with_zone_c(None)
    }

    fn gpu(&self, _: GpuRequest) -> Result<GpuSource> {
        Ok(GpuSource::default())
    }

    fn tasks(&self) -> Result<Vec<Task>> {
        Ok(lock(&self.tasks).remove(0))
    }

    fn path_of(&self, pid: u32) -> Option<String> {
        Some(format!("C:/apps/{pid}.exe"))
    }

    fn disk(&self) -> Result<Option<DiskInfo>> {
        Ok(None)
    }

    fn battery(&self) -> Result<Option<BatteryInfo>> {
        Ok(None)
    }

    fn watch_displays(&self, report: Report) -> Result<Subscription> {
        *lock(&self.report) = Some(report);
        let kept = Arc::clone(&self.report);
        Ok(Subscription::new(move || *lock(&kept) = None))
    }
}

fn card(name: &str, received: u64, sent: u64) -> Card {
    Card {
        name: name.into(),
        received,
        sent,
    }
}

fn task(pid: u32, name: &str, spent: u64, memory: u64) -> Task {
    Task {
        pid,
        name: name.into(),
        started: 1,
        spent,
        memory,
    }
}

#[test]
fn nothing_is_counted_until_somebody_asks_and_the_first_answer_is_a_real_one() {
    let made = Arc::new(Made::default());
    let sysinfo = Sysinfo::new(made.clone());
    assert_eq!(made.asked.load(Ordering::SeqCst), 0);
    let reading = sysinfo.base(BaseRequest::default()).unwrap();
    assert_eq!(reading.cores, [25.0, 75.0]);
    assert!((reading.cpu_percent - 50.0).abs() < 0.01);
    assert_eq!(
        (reading.memory_used_bytes, reading.memory_total_bytes),
        (None, 16)
    );
    assert_eq!((reading.network, reading.cpu_temperature), (None, None));
    assert_eq!(
        (reading.cpu_model.as_str(), reading.uptime_sec),
        ("Made up", 90)
    );
    let counted = made.asked.load(Ordering::SeqCst);
    sysinfo.base(BaseRequest::default()).unwrap();
    assert_eq!(
        made.asked.load(Ordering::SeqCst),
        counted,
        "asked again at once"
    );
}

#[test]
fn a_card_that_counts_anew_or_just_came_adds_nothing() {
    let old = vec![card("a", 1_000, 100), card("b", 9_000, 9_000)];
    let new = vec![
        card("a", 3_000, 200),
        card("b", 50, 9_500),
        card("vpn", 80_000, 80_000),
    ];
    let speed = rate(&old, &new, Duration::from_secs(2));
    assert_eq!(
        (speed.down_bytes_per_sec, speed.up_bytes_per_sec),
        (1_000, 50)
    );
}

#[test]
fn the_network_has_no_speed_before_there_are_two_counts() {
    let made = Made::default();
    *lock(&made.cards) = vec![vec![card("a", 0, 0)], vec![card("a", 1 << 20, 0)]];
    let sysinfo = Sysinfo::new(Arc::new(made));
    let request = BaseRequest::new().with_network(true);
    let begun = Instant::now();
    assert_eq!(sysinfo.base(request).unwrap().network, None);
    let speed = sysinfo.base(request).unwrap().network.unwrap();
    let slowest = f64::from(1 << 20) / begun.elapsed().as_secs_f64();
    let fastest = f64::from(1 << 20) / SHORT_SAMPLE.as_secs_f64();
    let down = speed.down_bytes_per_sec as f64;
    assert!(down >= slowest.floor() && down <= fastest.ceil(), "{speed:?}");
}

#[test]
fn processes_of_one_program_count_together_and_a_reused_number_does_not() {
    let old = vec![
        task(1, "web.exe", 0, 5),
        task(2, "Web.exe", 0, 9),
        task(3, "old.exe", 900, 1),
    ];
    let mut reused = task(3, "new.exe", 5_000_000, 1);
    reused.started = 2;
    let new = vec![
        task(1, "web.exe", 1_000_000, 5),
        task(2, "Web.exe", 1_000_000, 9),
        reused,
    ];
    let all = programs::merge(&old, &new, Duration::from_secs(1), |task| task.pid == 3);
    let web = all.iter().find(|merged| merged.program.count == 2).unwrap();
    assert!((web.program.cpu_percent - 20.0).abs() < 0.01);
    assert_eq!((web.program.memory_bytes, web.pid), (14, 2));
    let new = all
        .iter()
        .find(|merged| merged.program.name == "new.exe")
        .unwrap();
    assert!(new.program.is_self && new.program.cpu_percent == 0.0);
}

#[test]
fn the_list_holds_the_first_of_both_orders() {
    let made = Made::default();
    let first: Vec<Task> = (1..=20)
        .map(|at| task(at, &format!("p{at}"), 0, 0))
        .collect();
    let second = (1..=20)
        .map(|at| {
            task(
                at,
                &format!("p{at}"),
                u64::from(at) * 1_000,
                1_000 - u64::from(at),
            )
        })
        .collect();
    *lock(&made.tasks) = vec![first, second];
    let sysinfo = Sysinfo::new(Arc::new(made));
    let mut names: Vec<String> = sysinfo
        .top_programs(2)
        .unwrap()
        .into_iter()
        .map(|program| program.name)
        .collect();
    names.sort();
    assert_eq!(names, ["p1", "p19", "p2", "p20"]);
}

#[test]
fn top_keeps_memory_heavy_idle_programs_even_when_busy_ones_tie_the_threshold() {
    let made = Made::default();
    let first = vec![
        task(1, "busy1", 0, 100),
        task(2, "busy2", 0, 100),
        task(3, "busy3", 0, 100),
        task(4, "browser", 0, 8_000),
        task(5, "vm", 0, 4_000),
    ];
    let second = vec![
        task(1, "busy1", 5_000, 100),
        task(2, "busy2", 4_000, 100),
        task(3, "busy3", 3_000, 100),
        task(4, "browser", 0, 8_000),
        task(5, "vm", 0, 4_000),
    ];
    *lock(&made.tasks) = vec![first, second];
    let sysinfo = Sysinfo::new(Arc::new(made));
    let mut names: Vec<String> = sysinfo
        .top_programs(3)
        .unwrap()
        .into_iter()
        .map(|program| program.name)
        .collect();
    names.sort();
    assert_eq!(names, ["browser", "busy1", "busy2", "busy3", "vm"]);
}

#[test]
fn the_screens_count_as_on_until_told_otherwise() {
    let made = Arc::new(Made::default());
    let sysinfo = Sysinfo::new(made.clone());
    let heard = Heard::default();
    let mut flow = sysinfo.watch_displays(heard.out());
    assert!(begin(&mut flow).is_pending());
    lock(&made.report).as_ref().unwrap()(false);
    let told: Vec<_> = heard
        .take()
        .iter()
        .map(|said| said["awake"].clone())
        .collect();
    assert_eq!(told, [true, false]);
    drop(flow);
    assert!(lock(&made.report).is_none());
}

#[test]
fn the_time_to_full_and_health_come_only_from_what_the_battery_tells() {
    let cells = Cells {
        rate_mw: Some(30_000),
        now_mwh: Some(20_000),
        full_mwh: Some(50_000),
        design_mwh: Some(62_500),
    };
    let charging = detailed(BatteryInfo::new().with_charging(true), cells);
    assert_eq!(charging.time_to_full_minutes, Some(60));
    assert_eq!(charging.health_percent, Some(80.0));
    assert_eq!(detailed(BatteryInfo::new(), cells).time_to_full_minutes, None);
    let unknown = detailed(BatteryInfo::new().with_charging(true), Cells::default());
    assert_eq!(unknown, BatteryInfo::new().with_charging(true));
}

#[test]
fn sysinfo_service_caps_concurrent_calls() {
    use std::sync::{Condvar, mpsc};

    use app_system_base::{contract::Caller, oneshot};
    use fuyu_system_machine::sysinfo::Sysinfo as Contract;

    struct Blocking {
        entered: mpsc::Sender<()>,
        gate: (Mutex<bool>, Condvar),
    }

    impl Meter for Blocking {
        fn about(&self) -> About {
            About::default()
        }
        fn uptime_sec(&self) -> u64 {
            0
        }
        fn cores(&self) -> Result<Vec<Core>> {
            Ok(Vec::new())
        }
        fn memory(&self, _: bool) -> Result<Memory> {
            Ok(Memory::default())
        }
        fn cards(&self) -> Result<Vec<Card>> {
            Ok(Vec::new())
        }
        fn cpu_temperature(&self) -> CpuTemperature {
            CpuTemperature::default()
        }
        fn gpu(&self, _: GpuRequest) -> Result<GpuSource> {
            Ok(GpuSource::default())
        }
        fn tasks(&self) -> Result<Vec<Task>> {
            Ok(Vec::new())
        }
        fn path_of(&self, _: u32) -> Option<String> {
            None
        }
        fn disk(&self) -> Result<Option<DiskInfo>> {
            let _ = self.entered.send(());
            let (flag, ready) = &self.gate;
            let done = lock(flag);
            drop(ready.wait_while(done, |open| !*open));
            Ok(None)
        }
        fn battery(&self) -> Result<Option<BatteryInfo>> {
            Ok(None)
        }
        fn watch_displays(&self, _: Report) -> Result<Subscription> {
            Ok(Subscription::new(|| {}))
        }
    }

    let (entered, seen) = mpsc::channel();
    let meter = Arc::new(Blocking {
        entered,
        gate: (Mutex::new(false), Condvar::new()),
    });
    let service = SysinfoService(Arc::new(Sysinfo::new(meter.clone())));
    let mut pending = Vec::new();
    for _ in 0..MAX_CALLS {
        pending.push(service.disk(Caller::default(), ()));
    }
    for _ in 0..MAX_CALLS {
        seen.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    let overflow = oneshot::wait(service.disk(Caller::default(), ())).unwrap_err();
    assert_eq!(overflow.code, "busy");
    *lock(&meter.gate.0) = true;
    meter.gate.1.notify_all();
    for call in pending {
        oneshot::wait(call).unwrap();
    }
}
