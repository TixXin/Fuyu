#[test]
#[ignore = "reads this computer's foreground app, idle time, lock, power and network"]
fn reads_the_real_system() {
    let snapshot = super::snapshot();
    println!("{}", serde_json::to_string_pretty(&snapshot).unwrap_or_default());
    assert!(snapshot.idle.seconds < 86_400 * 30);
}
