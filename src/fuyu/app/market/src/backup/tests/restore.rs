use std::path::Path;

use super::*;

#[test]
fn a_requested_or_checkpoint_backup_is_not_pruned_and_no_room_clears_wanted() {
    let world = World::new(&BEFORE);
    let oldest = world.backups_on(NOW).make("1", Reason::Asked, None).unwrap();
    let checkpoint = world.backups_on(NOW + DAY).make("2", Reason::Update, None).unwrap();
    fs::create_dir_all(world.at("update")).unwrap();
    files::write(
        &world.at("update").join(crate::update::CHECKPOINT),
        &(NOW + DAY, "2", &checkpoint),
    )
    .unwrap();
    world.backups().ask_restore(&oldest).unwrap();
    for step in 2..=8 {
        world.fill(&[("engine/settings.json", &step.to_string())]);
        world.backups_on(NOW + step * 20 * DAY).make("1", Reason::Asked, None).unwrap();
    }
    let kept: Vec<String> = world.backups().list().into_iter().map(|one| one.name).collect();
    assert!(kept.contains(&oldest) && kept.contains(&checkpoint));

    let full = |_: &Path| Ok(1);
    let low = Backups { room: &full, ..world.backups() };
    assert!(matches!(low.before_opening("2").unwrap().restored, Some(Err(Trouble::NoRoom { .. }))));
    assert!(!world.backups().restoring().unwrap());

    world.backups().ask_restore(&oldest).unwrap();
    assert_eq!(world.open().restored, Some(Ok(oldest)));
}
