use super::*;

#[test]
fn a_course_waits_then_runs_to_the_end_and_is_never_longer_than_allowed() {
    let course = Course { length: Duration::from_millis(200), wait: Duration::from_millis(100), curve: Curve::Linear };
    assert_eq!(course.part(Duration::from_millis(100)), 0.0);
    assert!((course.part(Duration::from_millis(200)) - 0.5).abs() < 0.001);
    assert_eq!(course.part(Duration::from_millis(300)), 1.0);
    let long = Course { length: Duration::from_secs(9), wait: Duration::from_secs(9), curve: Curve::Linear };
    assert_eq!(long.lasts(), LONGEST + LONGEST_WAIT);
    assert_eq!(long.part(LONGEST + LONGEST_WAIT), 1.0);
    let instant = Course { length: Duration::ZERO, ..Course::default() };
    assert_eq!(instant.part(Duration::from_millis(2)), 1.0);
}

#[test]
fn every_curve_starts_at_nothing_and_ends_at_all() {
    for curve in [Curve::Out, Curve::InOut, Curve::Linear, Curve::Bezier([0.2, 0.0, 0.0, 1.0]), Curve::Bezier([f32::NAN, f32::NAN, 3.0, -9.0])] {
        assert_eq!(curve.at(0.0), 0.0, "{curve:?}");
        assert!((curve.at(1.0) - 1.0).abs() < 0.001, "{curve:?}");
    }
}

#[test]
fn a_pose_out_of_bounds_is_brought_back() {
    let pose = Pose { opacity: 7.0, x: f32::INFINITY, y: -9000.0 }.within();
    assert_eq!(pose, Pose { opacity: 1.0, x: 0.0, y: -FARTHEST });
}

#[test]
fn a_pulse_goes_down_to_its_lowest_and_back() {
    let pulse = Pulse { lowest: 0.4, length: Duration::from_millis(1000) };
    assert!((pulse.at(Duration::ZERO) - 1.0).abs() < 0.001);
    assert!((pulse.at(Duration::from_millis(500)) - 0.4).abs() < 0.001);
    assert!((pulse.at(Duration::from_millis(1000)) - 1.0).abs() < 0.001);
}
