use super::super::glide::Glides;

#[test]
fn a_glide_starts_where_the_widget_was_and_ends_at_its_place() {
    let mut glides = Glides::default();
    glides.start("a", 128.0, -64.0, 1000.0);
    assert_eq!(glides.offset("a", 200.0, 1000.0), (128.0, -64.0));
    let (x, y) = glides.offset("a", 200.0, 1100.0);
    assert!(x > 0.0 && x < 64.0 && y < 0.0 && y > -32.0);
    assert!(glides.settle(200.0, 1100.0));
    assert_eq!(glides.offset("a", 200.0, 1200.0), (0.0, 0.0));
    assert!(!glides.settle(200.0, 1200.0));
}

#[test]
fn a_length_of_nothing_means_no_movement() {
    let mut glides = Glides::default();
    glides.start("a", 128.0, 0.0, 0.0);
    assert_eq!(glides.offset("a", 0.0, 0.0), (0.0, 0.0));
    assert!(!glides.settle(0.0, 0.0));
}

#[test]
fn a_hair_of_movement_is_not_worth_a_glide() {
    let mut glides = Glides::default();
    glides.start("a", 0.4, -0.2, 0.0);
    assert!(!glides.settle(200.0, 0.0));
}
