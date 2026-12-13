#[test]
#[ignore = "needs a real desktop with the probed app open: FUYU_AX_PROBE=<app name>"]
fn snapshot_timing_probe() {
    use crate::computer_control::{SnapshotLimits, DEFAULT_DEPTH, MAX_NODES};
    use crate::platform::desktop_ax;
    use std::time::Instant;

    let Ok(needle) = std::env::var("FUYU_AX_PROBE") else {
        return;
    };
    let needle = needle.to_lowercase();
    let runs: usize = std::env::var("FUYU_AX_PROBE_RUNS").ok().and_then(|value| value.parse().ok()).unwrap_or(30);
    let windows = desktop_ax::list_windows();
    let window = windows
        .iter()
        .filter(|window| window.app_name.to_lowercase().contains(&needle) || window.bundle_or_exe.to_lowercase().contains(&needle))
        .max_by(|a, b| (!a.minimized, a.bounds.width * a.bounds.height).partial_cmp(&(!b.minimized, b.bounds.width * b.bounds.height)).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or_else(|| panic!("no window matches {needle}; saw {:?}", windows.iter().map(|w| &w.app_name).collect::<Vec<_>>()));
    let limits = SnapshotLimits { max_depth: DEFAULT_DEPTH, max_nodes: MAX_NODES, interactive_only: true };
    let cold = Instant::now();
    let first = desktop_ax::snapshot(window, &limits).expect("first snapshot");
    let cold_ms = cold.elapsed().as_secs_f64() * 1000.0;
    let mut times = Vec::with_capacity(runs);
    let mut count = first.len();
    for _ in 0..runs {
        let started = Instant::now();
        count = desktop_ax::snapshot(window, &limits).expect("snapshot").len();
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let pick = |p: f64| times[((times.len() as f64 * p).ceil() as usize).saturating_sub(1).min(times.len() - 1)];
    let captured = desktop_ax::capture(window).map(|(w, h, _)| format!("{w}x{h}")).unwrap_or_else(|error| format!("{error:?}"));
    println!(
        "PROBE app={} title={:?} minimized={} nodes={count} cold_ms={cold_ms:.1} p50_ms={:.1} p95_ms={:.1} max_ms={:.1} runs={runs} capture={captured}",
        window.app_name,
        window.title,
        window.minimized,
        pick(0.5),
        pick(0.95),
        times[times.len() - 1]
    );
    for node in first.iter().take(12) {
        println!("  {:?} {} {:?}", node.path, node.role, node.name);
    }
}

#[test]
#[ignore = "needs a real desktop with a scratch text window open: FUYU_AX_ACT_PROBE=<app name>"]
fn act_round_trip_probe() {
    use crate::computer_control::{guards::RefTarget, NativeAction, NativeError, SnapshotLimits, DEFAULT_DEPTH, MAX_NODES};
    use crate::platform::desktop_ax;

    let Ok(needle) = std::env::var("FUYU_AX_ACT_PROBE") else {
        return;
    };
    let needle = needle.to_lowercase();
    let window = desktop_ax::list_windows()
        .into_iter()
        .find(|window| window.app_name.to_lowercase().contains(&needle))
        .expect("probe window");
    let limits = SnapshotLimits { max_depth: DEFAULT_DEPTH, max_nodes: MAX_NODES, interactive_only: true };
    let nodes = desktop_ax::snapshot(&window, &limits).expect("snapshot");
    let field = nodes.iter().find(|node| node.role == "textArea" || node.role == "textField").expect("a text node");
    let target = RefTarget::of(&window, field);
    desktop_ax::act(&window, &target, &NativeAction::SetValue("fuyu-probe".to_owned())).expect("setValue");
    let after = desktop_ax::snapshot(&window, &limits).expect("snapshot again");
    let value = after.iter().find(|node| node.path == field.path).and_then(|node| node.value.clone());
    assert_eq!(value.as_deref(), Some("fuyu-probe"));
    let wrong_role = RefTarget { role: "button".to_owned(), ..target.clone() };
    assert_eq!(desktop_ax::act(&window, &wrong_role, &NativeAction::Press), Err(NativeError::Stale));
    let wrong_name = RefTarget { name: format!("{} (moved)", target.name), ..target.clone() };
    assert_eq!(desktop_ax::act(&window, &wrong_name, &NativeAction::Focus), Err(NativeError::Stale));
    println!("ACT_PROBE app={} path={:?} role={} value={value:?}", window.app_name, field.path, field.role);
}

#[test]
#[ignore = "needs a real desktop with a calculator open: FUYU_AX_PRESS_PROBE=<app name>"]
fn calculator_press_probe() {
    use crate::computer_control::{guards::RefTarget, NativeAction, NativeError, SnapshotLimits, DEFAULT_DEPTH, MAX_NODES};
    use crate::platform::desktop_ax;

    let Ok(needle) = std::env::var("FUYU_AX_PRESS_PROBE") else {
        return;
    };
    let needle = needle.to_lowercase();
    let runs: usize = std::env::var("FUYU_AX_PROBE_RUNS").ok().and_then(|value| value.parse().ok()).unwrap_or(10);
    let keys = std::env::var("FUYU_AX_PRESS_KEYS").unwrap_or_else(|_| "全部清除|清除|All Clear|Clear,7,8".to_owned());
    let keys: Vec<Vec<String>> = keys.split(',').map(|key| key.split('|').map(str::to_owned).collect()).collect();
    let [clear_names, seven_names, eight_names] = &keys[..] else {
        panic!("FUYU_AX_PRESS_KEYS needs three comma separated groups");
    };
    let window = desktop_ax::list_windows()
        .into_iter()
        .filter(|window| window.app_name.to_lowercase().contains(&needle) || window.title.to_lowercase().contains(&needle))
        .max_by(|a, b| (a.bounds.width * a.bounds.height).partial_cmp(&(b.bounds.width * b.bounds.height)).unwrap_or(std::cmp::Ordering::Equal))
        .expect("probe window");
    let buttons = SnapshotLimits { max_depth: DEFAULT_DEPTH, max_nodes: MAX_NODES, interactive_only: true };
    let display = || {
        #[cfg(target_os = "macos")]
        let texts = desktop_ax::static_texts(&window);
        #[cfg(not(target_os = "macos"))]
        let texts = desktop_ax::snapshot(&window, &SnapshotLimits { max_depth: DEFAULT_DEPTH, max_nodes: MAX_NODES, interactive_only: false })
            .map(|nodes| nodes.into_iter().filter(|node| node.role == "text").map(|node| node.name).collect::<Vec<_>>())
            .unwrap_or_default();
        texts.join(" | ")
    };
    let (mut pressed, mut refused, mut wrong) = (0, 0, 0);
    for run in 0..runs {
        let nodes = desktop_ax::snapshot(&window, &buttons).expect("snapshot");
        let find = |names: &[String]| {
            names.iter().find_map(|name| nodes.iter().find(|node| node.role == "button" && node.name.trim() == name)).unwrap_or_else(|| {
                panic!("no button named {names:?}; saw {:?}", nodes.iter().map(|node| (&node.role, &node.name)).collect::<Vec<_>>())
            })
        };
        let (clear, seven, eight) = (find(clear_names), find(seven_names), find(eight_names));
        let seven_target = RefTarget::of(&window, seven);
        let eight_target = RefTarget::of(&window, eight);
        let cleared = desktop_ax::act(&window, &RefTarget::of(&window, clear), &NativeAction::Press);
        let seven_result = desktop_ax::act(&window, &seven_target, &NativeAction::Press);
        let shown = display();
        match &seven_result {
            Ok(()) if eight_names.iter().any(|name| shown.contains(name.as_str())) => wrong += 1,
            Ok(()) => pressed += 1,
            Err(_) => refused += 1,
        }
        let shifted_path = RefTarget { path: eight.path.clone(), ..seven_target.clone() };
        let swapped_identity = RefTarget { identity: seven_target.identity.clone(), ..eight_target.clone() };
        let again = desktop_ax::snapshot(&window, &buttons).expect("snapshot again");
        let same_identity = again.iter().find(|node| node.name == seven.name).map(|node| node.identity == seven.identity);
        println!(
            "PRESS_PROBE run={run} nodes={} clear={:?}:{cleared:?} seven={seven_result:?} display={shown:?} shifted_path={:?} swapped_identity={:?} identity_stable={same_identity:?}",
            nodes.len(),
            clear.name,
            desktop_ax::act(&window, &shifted_path, &NativeAction::Focus),
            desktop_ax::act(&window, &swapped_identity, &NativeAction::Focus),
        );
        assert_eq!(desktop_ax::act(&window, &shifted_path, &NativeAction::Focus), Err(NativeError::Stale));
    }
    let _ = desktop_ax::snapshot(&window, &buttons).ok().and_then(|nodes| {
        let clear = nodes.iter().find(|node| node.role == "button" && clear_names.iter().any(|name| name == node.name.trim()))?;
        desktop_ax::act(&window, &RefTarget::of(&window, clear), &NativeAction::Press).ok()
    });
    println!("PRESS_PROBE app={} runs={runs} pressed={pressed} refused={refused} wrong={wrong}", window.app_name);
    assert_eq!(wrong, 0);
}
