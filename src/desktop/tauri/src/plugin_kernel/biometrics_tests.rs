use super::{biometrics_available, biometry_info, check_plugin, check_reason, map_la_error, Waiting};

#[test]
fn plugin_id_validation_rejects_empty_and_traversal() {
    assert!(check_plugin("test", "@ann/auth").is_ok());
    assert!(check_plugin("test", "").is_err());
    assert!(check_plugin("test", "../escape").is_err());
    assert!(check_plugin("test", "/abs").is_err());
    assert!(check_plugin("test", &"a".repeat(215)).is_err());
}

#[test]
fn reason_validation_trims_and_bounds_length() {
    assert_eq!(check_reason("test", "  Unlock vault  ").ok().as_deref(), Some("Unlock vault"));
    assert!(check_reason("test", "").is_err());
    assert!(check_reason("test", "   ").is_err());
    assert!(check_reason("test", &"a".repeat(201)).is_err());
    assert!(check_reason("test", &"中".repeat(200)).is_ok());
}

#[test]
fn biometry_type_maps_known_kinds() {
    assert_eq!(biometry_info(1), Some(("touch-id", "Touch ID")));
    assert_eq!(biometry_info(2), Some(("face-id", "Face ID")));
    assert_eq!(biometry_info(4), Some(("optic-id", "Optic ID")));
    assert_eq!(biometry_info(0), None);
    assert_eq!(biometry_info(99), None);
}

#[test]
fn la_error_codes_map_to_stable_service_errors() {
    assert_eq!(map_la_error(Some(-2)), "cancelled");
    assert_eq!(map_la_error(Some(-4)), "cancelled");
    assert_eq!(map_la_error(Some(-9)), "cancelled");
    assert_eq!(map_la_error(Some(-5)), "unavailable");
    assert_eq!(map_la_error(Some(-6)), "unavailable");
    assert_eq!(map_la_error(Some(-7)), "not-enrolled");
    assert_eq!(map_la_error(Some(-8)), "lockout");
    assert_eq!(map_la_error(Some(-1)), "failed");
    assert_eq!(map_la_error(None), "failed");
}

#[test]
fn waiting_guard_prevents_concurrent_prompts() {
    let first = Waiting::take();
    assert!(first.is_some());
    assert!(Waiting::take().is_none());
    drop(first);
    assert!(Waiting::take().is_some());
}

#[test]
fn availability_probe_returns_consistent_shape() {
    let probe = biometrics_available("@fuyu-test/biometrics".to_owned());
    assert!(probe.is_ok());
    if let Ok(status) = probe {
        if status.available {
            assert!(status.kind.is_some());
            assert!(status.label.is_some());
        } else {
            assert!(status.kind.is_none());
            assert!(status.label.is_none());
        }
    }
}
