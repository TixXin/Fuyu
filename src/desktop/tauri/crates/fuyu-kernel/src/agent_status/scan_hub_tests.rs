use super::*;

fn claude_file(home: &std::path::Path, id: &str) {
    let project = home.join(".claude").join("projects").join("proj");
    std::fs::create_dir_all(&project).unwrap();
    let line = format!(
        "{{\"type\":\"user\",\"sessionId\":\"{id}\",\"cwd\":\"/tmp/x\",\"timestamp\":\"2026-01-01T00:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"hello\"}}}}\n"
    );
    std::fs::write(project.join(format!("{id}.jsonl")), line).unwrap();
}

#[test]
fn a_read_inside_the_max_age_reuses_the_scan_and_a_scan_reports_changes() {
    let root = std::env::temp_dir().join(format!("fuyu-scan-hub-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, app) = (root.join("home"), root.join("app"));
    std::fs::create_dir_all(&app).unwrap();
    claude_file(&home, "hub-a");
    let window = 7 * 24 * 60 * 60 * 1000 + 17;
    clear();

    let first = read(&home, &app, &app, window, 60_000);
    assert!(first.fresh && first.changed);
    claude_file(&home, "hub-b");
    let second = read(&home, &app, &app, window, 60_000);
    assert!(!second.fresh);
    assert!(Arc::ptr_eq(&first.scanned, &second.scanned));

    let third = (0..240)
        .find_map(|_| {
            let read = scan(&home, &app, &app, window);
            if !read.changed {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            read.changed.then_some(read)
        })
        .expect("the new session file must show up once the folder watch reports it");
    assert!(third.fresh);
    assert!(third.scanned.raw.len() > first.scanned.raw.len());
    let fourth = scan(&home, &app, &app, window);
    assert!(fourth.fresh && !fourth.changed);
    assert!(cached(window, 60_000).is_some());
    assert!(cached(window + 1, 60_000).is_none());
    let _ = std::fs::remove_dir_all(&root);
}
