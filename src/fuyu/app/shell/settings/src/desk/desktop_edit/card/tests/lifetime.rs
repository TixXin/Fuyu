use super::*;

fn numbered_pair(f: &Fixture) -> Saved {
    let mut disk = f.stored();
    disk["made"] = json!(42);
    disk["items"][0]["id"] = json!("41");
    disk["items"][0]["click_through"] = json!(true);
    disk["items"][1]["id"] = json!("42");
    f.kept.set(DESKTOP, &disk).unwrap();
    f.desk.desktop().0
}

#[tokio::test]
async fn checked_saves_require_the_original_kernel_and_a_live_instance_even_for_identical_values() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let owners = f.install(runtime).await;
        let original = numbered_pair(&f);
        let kernel = Arc::downgrade(&f.kernel);
        let first = Arc::new(());
        let stale = Arc::downgrade(&first);
        let without = remove(&original, "41");
        let disk = f.stored();
        f.kept.set(DESKTOP, &without).unwrap();
        drop(first);
        f.kept.set(DESKTOP, &disk).unwrap();
        let next = Arc::new(());
        let live = Arc::downgrade(&next);
        let other = Arc::new(f.kernel.downgrade().upgrade().unwrap());
        let told = Told::default();
        let heard = f.watch_writes();
        let desk: &dyn Source = &f.desk;
        let drafts = [configure(&original), switch(&original, "41"), without];
        for proposed in &drafts {
            let save = |source: &dyn Source, origin: &Weak<Kernel>, instance: &Weak<()>| {
                source.set_desktop_card_checked(&original, proposed, "41", &owners, origin, instance)
            };
            assert_eq!(save(&told, &kernel, &live), Ok(Conflict));
            assert_eq!(save(desk, &kernel, &Weak::new()), Ok(Conflict));
            assert_eq!(save(desk, &Weak::new(), &live), Ok(Conflict));
            assert_eq!(save(desk, &kernel, &stale), Ok(Conflict));
            assert_eq!(save(desk, &Arc::downgrade(&other), &live), Ok(Conflict));
        }
        assert!(heard.try_recv().is_err());
        assert!(told.take().is_empty());
        assert_eq!(f.stored(), disk);
        let save = |instance| desk.set_desktop_card_checked(&original, &drafts[0], "41", &owners, &kernel, instance);
        assert_eq!(save(&live), Ok(Written));
        assert_eq!(save(&live), Ok(Unchanged));
        assert_eq!(save(&stale), Ok(Conflict));
        assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
        assert!(heard.try_recv().is_err());
        assert_eq!(f.desk.desktop().0, drafts[0]);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn checked_configuration_merges_the_current_position_and_rejects_a_reinstall() {
    for runtime in ["rust", "node"] {
        let f = Fixture::new();
        let first = f.install(runtime).await;
        let original = numbered_pair(&f);
        let proposed = configure(&original);
        let kernel = Arc::downgrade(&f.kernel);
        let instance = Arc::new(());
        let live = Arc::downgrade(&instance);
        let mut current = f.stored();
        current["items"][0]["left"] = json!(48);
        current["items"][1]["top"] = json!(160);
        current["items"][1]["settings"]["city"] = json!("Tokyo");
        current["items"][1]["revision"] = json!(2);
        current["locked"] = json!(true);
        f.kept.set(DESKTOP, &current).unwrap();
        let again = f.install(runtime).await;
        let heard = f.watch_writes();
        let save = |owner| f.desk.set_desktop_card_checked(&original, &proposed, "41", owner, &kernel, &live);
        assert_eq!(save(&first), Ok(Conflict));
        assert_eq!(f.stored(), current);
        assert!(heard.try_recv().is_err());
        assert_eq!(save(&again), Ok(Written));
        assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
        assert!(heard.try_recv().is_err());
        current["items"][0]["settings"]["city"] = json!("Oslo");
        current["items"][0]["revision"] = json!(5);
        assert_eq!(f.stored(), current);
        f.kernel.close().await;
    }
}

#[tokio::test]
async fn missing_packages_allow_recovery_only_for_the_live_copy_with_a_stored_number() {
    let f = Fixture::new();
    let original = numbered_pair(&f);
    let owners = f.kernel.plugin_states();
    let kernel = Arc::downgrade(&f.kernel);
    let owner = Arc::new(());
    let instance = Arc::downgrade(&owner);
    let restored = switch(&original, "41");
    let removed = remove(&restored, "41");
    let save = |before: &Saved, proposed: &Saved, instance: &Weak<()>| {
        f.desk.set_desktop_card_checked(before, proposed, "41", &owners, &kernel, instance)
    };
    let disk = f.stored();
    let mut raw = disk.clone();
    raw["items"][1].as_object_mut().unwrap().remove("id");
    raw["made"] = json!(41);
    f.kept.set(DESKTOP, &raw).unwrap();
    assert_eq!(f.desk.desktop().0, original);
    let sibling = Arc::new(());
    assert_eq!(f.desk.set_desktop_card_checked(
        &original, &switch(&original, "42"), "42", &owners, &kernel, &Arc::downgrade(&sibling),
    ), Ok(Conflict));
    assert_eq!(save(&original, &remove(&original, "41"), &instance), Ok(Conflict));
    assert_eq!(f.stored(), raw);
    f.kept.set(DESKTOP, &disk).unwrap();
    let heard = f.watch_writes();
    let stale = Arc::downgrade(&sibling);
    drop(sibling);
    assert_eq!(save(&original, &configure(&original), &instance), Ok(Conflict));
    assert_eq!(save(&original, &restored, &stale), Ok(Conflict));
    assert_eq!(save(&original, &remove(&original, "41"), &stale), Ok(Conflict));
    assert!(heard.try_recv().is_err());
    assert_eq!(save(&original, &restored, &instance), Ok(Written));
    assert_eq!(save(&restored, &removed, &instance), Ok(Written));
    assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
    assert_eq!(heard.try_recv(), Ok(Err(SettingsError::Busy)));
    assert!(heard.try_recv().is_err());
    assert_eq!(f.desk.desktop().0, removed);
    f.kernel.close().await;
}
