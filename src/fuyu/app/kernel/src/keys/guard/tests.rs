use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use crate::{
    KeyOutcome, Status,
    fake::{World, quiet},
    lock,
};

#[tokio::test]
async fn a_late_cleanup_cannot_expire_a_replacement_package_or_unit() {
    const ID: &str = "@sample/keys";
    const COMMAND: &str = r#"commands = [{ id = "open", title = { zh = "打开", en = "Open" } }]"#;
    let world = World::new();
    world.fakes.script("keys", quiet);
    world.install(ID, "keys", COMMAND).await;
    world.up(ID).await;
    let k = &world.kernel;
    let previous = Arc::clone(&lock(&k.0.book).packages[ID]);
    world.install(ID, "keys", COMMAND).await;
    world.up(ID).await;
    let fresh = k.key_snapshot(ID, "open").unwrap();
    let (_, receipt) = k.set_key_if_with_receipt(&fresh, Some("F8")).unwrap();
    let receipt = receipt.unwrap();
    let (old_tx, _rx) = mpsc::unbounded_channel();
    let old_status = Arc::new(Mutex::new(Status::Off { why: None }));
    {
        let mut book = lock(&k.0.book);
        let unit = book.units[ID].clone();
        let current = Arc::clone(&book.packages[ID]);
        book.expire_key_edits(Some(&previous), &unit.tx, &unit.status);
        book.expire_key_edits(Some(&current), &old_tx, &unit.status);
        book.expire_key_edits(Some(&current), &unit.tx, &old_status);
    }
    assert_eq!(k.key_snapshot(ID, "open").unwrap(), receipt);
    assert_eq!(k.set_key_if(&receipt, None), Ok(KeyOutcome::Saved));
    assert_eq!(k.key_snapshot(ID, "open").unwrap().override_key(), None);
}
