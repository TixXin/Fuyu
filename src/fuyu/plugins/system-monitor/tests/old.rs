mod world;

use serde_json::json;
use fuyu_system_machine::sysinfo::CpuTemperature;
use system_monitor::old::{CONFIG_DIR, MAX_OLD_BYTES};
use world::{World, bar, page, shows};

const LEGACY_HOME: &str = "C:/Users/me/.fuyu";

fn old_path(file: &str) -> String {
    format!("{LEGACY_HOME}/{CONFIG_DIR}/{file}")
}

#[test]
fn imports_old_config_and_remembered_thermal_zone_once() {
    let world = World::windows();
    world.legacy.set_home(LEGACY_HOME);
    world.fs.put(
        &old_path("config.json"),
        serde_json::to_vec(&json!({
            "intervalMs": 5000,
            "showOnBar": true,
            "barCpu": true,
            "barMemory": false,
            "barCpuTemperature": true,
            "barGpuTemperature": true,
            "barVram": true,
            "barNetwork": true,
            "barDisk": false,
            "barBattery": true,
            "backgroundHistory": true,
            "layout": "single"
        }))
        .expect("config json"),
    );
    world.fs.put(
        &old_path("thermal-zone.json"),
        br#"{"fixedC": 27.8}"#.to_vec(),
    );
    world.sysinfo.set_cpu_temp(Some(CpuTemperature {
        sensor_c: None,
        zone_c: Some(27.8),
    }));

    let mut fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().remembered_zone_c, Some(27.8));

    let carried = world.legacy.carried();
    assert_eq!(carried.get("intervalMs"), Some(&json!(5000)));
    assert_eq!(carried.get("barMemory"), Some(&json!(false)));
    assert_eq!(carried.get("barCpuTemperature"), Some(&json!(true)));
    assert_eq!(carried.get("barVram"), Some(&json!(true)));
    assert_eq!(carried.get("layout"), Some(&json!("single")));

    fake.change_settings(carried);
    fake.show(&bar());
    let sample = fake.plugin().sample.as_ref().expect("sample");
    assert_eq!(
        sample.cpu_temperature_c,
        system_monitor::model::Reading::Absent,
        "remembered fixed thermal-zone placeholder imported from thermal-zone.json must hide immediately"
    );
}

#[test]
fn falls_back_to_bak_when_primary_config_is_damaged_and_retries_when_incomplete() {
    let incomplete_world = World::windows();
    incomplete_world.legacy.set_home(LEGACY_HOME);
    incomplete_world.legacy.set_incomplete(true);
    incomplete_world
        .fs
        .put(&old_path("config.json"), br#"{"intervalMs": 1000}"#.to_vec());

    let first = incomplete_world.fake().start();
    assert!(!first.plugin().imported);
    assert!(incomplete_world.legacy.carried().is_empty());

    incomplete_world.legacy.set_incomplete(false);
    let second = incomplete_world.fake().start();
    assert!(second.plugin().imported);
    assert_eq!(incomplete_world.legacy.carried().get("intervalMs"), Some(&json!(1000)));

    let bak_world = World::windows();
    bak_world.legacy.set_home(LEGACY_HOME);
    bak_world.fs.put(&old_path("config.json"), b"{broken json".to_vec());
    bak_world.fs.put(
        &old_path("config.json.bak"),
        br#"{"intervalMs": 10000, "barNetwork": true}"#.to_vec(),
    );
    let recovered = bak_world.fake().start();
    assert!(recovered.plugin().imported);
    assert_eq!(bak_world.legacy.carried().get("intervalMs"), Some(&json!(10000)));
    assert_eq!(bak_world.legacy.carried().get("barNetwork"), Some(&json!(true)));

    let broken_world = World::windows();
    broken_world.legacy.set_home(LEGACY_HOME);
    broken_world.fs.put(&old_path("config.json"), b"{not valid json".to_vec());
    let mut broken = broken_world.fake().start();
    assert!(!broken.plugin().imported);
    broken.show(&page());
    assert!(shows(&mut broken, &page(), "旧版配置文件已损坏"));
}

#[test]
fn four_megabyte_old_config_streams_in_chunks_across_multiple_turns_and_asks_afresh() {
    let world = World::windows();
    world.legacy.set_home(LEGACY_HOME);

    let prefix = r#"{"intervalMs":1000,"barNetwork":true,"layout":"double","extra":""#;
    let suffix = r#""}"#;
    let target_size = 4_000_000_usize;
    let pad_len = target_size - prefix.len() - suffix.len();
    let mut big_json = String::with_capacity(target_size);
    big_json.push_str(prefix);
    big_json.push_str(&"x".repeat(pad_len));
    big_json.push_str(suffix);
    assert_eq!(big_json.len(), target_size);
    assert!((big_json.len() as u64) <= MAX_OLD_BYTES);

    world.fs.put(&old_path("config.json"), big_json.into_bytes());

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert!(
        world.timer.waits().len() >= 10,
        "expected 4 MB legacy file to yield across many turns via Pace, got {} waits",
        world.timer.waits().len()
    );
    assert!(
        fake.wants_afresh(),
        "plugin should request start_afresh after importing a 4 MB legacy file"
    );
    let carried = world.legacy.carried();
    assert_eq!(carried.get("intervalMs"), Some(&json!(1000)));
    assert_eq!(carried.get("barNetwork"), Some(&json!(true)));
    assert_eq!(carried.get("layout"), Some(&json!("double")));
}

#[test]
fn oversized_old_config_above_four_megabytes_is_refused_cleanly_with_page_notice() {
    let world = World::windows();
    world.legacy.set_home(LEGACY_HOME);

    let oversized = vec![b' '; (MAX_OLD_BYTES as usize) + 65_536];
    world.fs.put(&old_path("config.json"), oversized);

    let mut fake = world.fake().start();
    assert!(fake.plugin().imported);
    fake.show(&page());
    assert!(shows(&mut fake, &page(), "超过 4 MB"));
}
