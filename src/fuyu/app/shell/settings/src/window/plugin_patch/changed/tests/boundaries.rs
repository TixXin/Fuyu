use super::*;

fn save_defaults(example: &Example, id: &str) {
    example.kernel.set(id, "sound", Some(json!(true))).unwrap();
    example.kernel.set(id, "items", Some(items("B"))).unwrap();
}

#[gpui::test]
async fn earlier_windows_and_path_pickers_cannot_edit_the_new_list(cx: &mut TestAppContext) {
    let example = Example::new(cx);
    let fields = FIELDS.replace("settings = [", r#"settings = [
  { key = "file", kind = "file", default = "", title = { zh = "文件", en = "File" } },"#);
    example.add(RUST, &fields);
    save_defaults(&example, RUST);
    example.kernel.set(RUST, "file", Some(json!(""))).unwrap();
    let old = {
        let (other, cx) = example.open(RUST, cx);
        settle(&other, cx).await;
        turn(&other, cx, pages::CHANGED, None);
        let form = other.read_with(cx, |view, _| view.form.clone());
        cx.update(|window, _| window.remove_window());
        form
    };
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    let (picker, before) = view.read_with(cx, |view, _| (view.forms.stamp(RUST).unwrap(), view.changes));
    overview(&view, cx, 3);
    replay(&view, cx, &old, RUST);
    let picker = cx.update(|window, cx| view.update(cx, |view, cx| {
        let file = spec::key(RUST, "file");
        assert_eq!(view.form.read(cx).value(&file), Some(Value::Text("".into())));
        view.picked_paths(&picker, &file, vec!["late".into()], window, cx);
        assert_eq!(view.changes, before);
        view.forms.stamp(RUST).unwrap()
    }));
    turn(&view, cx, pages::PLUGINS, Some(RUST));
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.picked_paths(&picker, &spec::key(RUST, "file"), vec!["late".into()], window, cx);
        assert_eq!(view.changes, before);
    }));
    example.saved(RUST, Some(true), Some("B")).await;
    let saved = example.kernel.settings_snapshot(RUST).await.unwrap();
    assert!(saved.is_set("file"));
    assert_eq!(saved.values()["file"], "");
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
}

#[gpui::test]
async fn a_draft_on_an_override_and_a_queued_return_to_default_each_count_once(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    example.add(RUST, FIELDS);
    example.kernel.set(RUST, "items", Some(items("B"))).unwrap();
    example.start(RUST);
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    let release = pause(&view, cx);
    for _ in 0..2 { press(cx, Role::Switch, "Sound"); }
    edit(&view, cx, RUST, "A");
    example.saved(RUST, None, Some("B")).await;
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Items"), 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    press(cx, Role::Button, "Reset Items");
    overview(&view, cx, 1);
    release.send(()).unwrap();
    settle(&view, cx).await;
    example.saved(RUST, Some(true), None).await;
    example.notice(RUST, false, "B");
    example.notice(RUST, true, "B");
    example.notice(RUST, true, "B");
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 3);
    turn(&view, cx, pages::SHORTCUTS, None);
    press(cx, Role::Switch, "Page arrows beside the panel");
    settle(&view, cx).await;
    overview(&view, cx, 2);
    press(cx, Role::Switch, "Page arrows beside the panel");
    settle(&view, cx).await;
    overview(&view, cx, 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

async fn reload(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.reload(window, cx)));
    settle(view, cx).await;
}

#[gpui::test]
async fn a_conflict_restores_the_winning_table_without_a_second_write_or_notice(cx: &mut TestAppContext) {
    let mut example = Example::new(cx);
    example.add(NODE, FIELDS);
    save_defaults(&example, NODE);
    example.start(NODE);
    let (view, cx) = example.open(NODE, cx);
    settle(&view, cx).await;
    overview(&view, cx, 2);
    let (before, old) = view.read_with(cx, |view, _| (view.changes, view.form.clone()));
    let release = pause(&view, cx);
    press(cx, Role::Button, "Reset Items");
    assert_eq!(count(cx, "Reset Items"), 0);
    assert_eq!(count(cx, "Reset Sound"), 1);
    example.kernel.set(NODE, "items", Some(items("X"))).unwrap();
    example.notice(NODE, true, "X");
    release.send(()).unwrap();
    settle(&view, cx).await;
    settle(&view, cx).await;
    replay(&view, cx, &old, NODE);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.changes, before + 1);
        assert!(view.problem.is_some());
        assert_eq!(view.review.get(&format!("{NODE} items")), Some(&None));
        assert_eq!(view.form.read(cx).value(&format!("record {NODE} items 1:b name")), Some(Value::Text("X".into())));
    });
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Items"), 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    turn(&view, cx, pages::PLUGINS, Some(NODE));
    assert_eq!(count(cx, "Reset Items"), 1);
    example.saved(NODE, Some(true), Some("X")).await;
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
    assert!(example.changes.try_recv().is_err());
}

#[gpui::test]
async fn failed_tail_and_replacement_cannot_grant_old_callbacks_another_reset(cx: &mut TestAppContext) {
    let example = Example::new(cx);
    for id in [RUST, NODE] {
        example.add(id, FIELDS);
        save_defaults(&example, id);
    }
    let (view, cx) = example.open(RUST, cx);
    settle(&view, cx).await;
    let before = view.read_with(cx, |view, _| view.changes);
    overview(&view, cx, 4);
    press(cx, Role::Button, "Reset Sound");
    settle(&view, cx).await;
    press(cx, Role::Button, "Reset Items");
    settle(&view, cx).await;
    example.saved(RUST, None, None).await;
    overview(&view, cx, 2);
    let (old, patch) = cx.update(|_, cx| view.update(cx, |view, _| {
        let owner = view.forms.owners.get_mut(NODE).unwrap();
        (view.form.clone(), owner.queue([("sound".into(), None)].into()))
    }));
    let failed = patch.save(None).await;
    assert!(!failed.saved());
    cx.update(|window, cx| view.update(cx, |view, cx| view.rebuild(window, cx)));
    assert_eq!(count(cx, "Reset Sound") + count(cx, "Reset Items"), 0);
    replay(&view, cx, &old, NODE);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        assert!(!view.receive_patch(failed, window, cx));
    }));
    settle(&view, cx).await;
    replay(&view, cx, &old, NODE);
    assert_eq!(count(cx, "Reset Sound") + count(cx, "Reset Items"), 2);
    let old = view.read_with(cx, |view, _| view.form.clone());
    example.add(NODE, FIELDS);
    cx.update(|window, cx| view.update(cx, |view, cx| view.rebuild(window, cx)));
    assert_eq!(count(cx, "Reset Sound") + count(cx, "Reset Items"), 0);
    replay(&view, cx, &old, NODE);
    reload(&view, cx).await;
    replay(&view, cx, &old, NODE);
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Items"), 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    let old = view.read_with(cx, |view, _| view.form.clone());
    let upgrade = FIELDS.replace("1.0.0", "1.1.0").replace("default = true", "default = false")
        .replace("name = \"B\"", "name = \"C\"");
    for id in [RUST, NODE] { example.add(id, &upgrade); }
    reload(&view, cx).await;
    replay(&view, cx, &old, NODE);
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Items"), 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    let inherited = example.kernel.settings_snapshot(RUST).await.unwrap();
    assert!(!inherited.is_set("sound") && !inherited.is_set("items"));
    assert_eq!(inherited.values()["sound"], false);
    assert_eq!(inherited.values()["items"], items("C"));
    example.saved(NODE, Some(true), Some("B")).await;
    for (id, n) in [(RUST, 0), (NODE, 1)] {
        turn(&view, cx, pages::PLUGINS, Some(id));
        assert_eq!(count(cx, "Reset Sound"), n);
        assert_eq!(count(cx, "Reset Items"), n);
        replay(&view, cx, &old, id);
    }
    assert_eq!(view.read_with(cx, |view, _| view.changes), before + 2);
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
}

#[gpui::test]
async fn visibility_uses_the_queued_switch_and_only_setting_rows_are_counted(cx: &mut TestAppContext) {
    let example = Example::new(cx);
    let fields = FIELDS.replace("id_key =", "disabled_if = { key = \"sound\", is = false }, id_key =")
        .replace("settings = [", r#"settings = [
  { key = "note", kind = "text", default = "ok", show_if = { key = "sound" }, title = { zh = "备注", en = "Note" } },
  { key = "empty", kind = "text", title = { zh = "空", en = "Empty" } },
  { key = "pass", kind = "password", secret_id = "sample", title = { zh = "密码", en = "Password" } },"#);
    example.add(RUST, &fields);
    example.add(NODE, FIELDS);
    example.kernel.set(RUST, "note", Some(json!("ok"))).unwrap();
    example.kernel.set(RUST, "empty", Some(json!("value"))).unwrap();
    example.kernel.set(RUST, "items", Some(items("B"))).unwrap();
    let (view, cx) = example.open(NODE, cx);
    settle(&view, cx).await;
    cx.update(|_, cx| view.update(cx, |view, _| {
        let owner = view.facts.entries.iter_mut().find(|e| e.plugin == RUST).unwrap();
        owner.values.blocks.push(serde_json::from_value(json!({
            "id":"items", "kind":"preview", "view_id":"sample", "target":NODE, "watch":["sound"]
        })).unwrap());
        let entries = view.facts.entries.clone();
        let before = (view.reading, view.changes);
        let stamp = view.forms.stamp(RUST).unwrap();
        for _ in 0..2 {
            let keys: Vec<_> = view.changed_sections().into_iter()
                .flat_map(|s| s.fields).map(|f| f.key).collect();
            assert_eq!(keys, [spec::key(RUST, "note"), spec::key(RUST, "items")]);
        }
        assert_eq!(entries, view.facts.entries);
        assert_eq!(before, (view.reading, view.changes));
        assert!(view.forms.current(&stamp) && view.forms.record_resets.is_empty());
    }));
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Note"), 1);
    assert_eq!(count(cx, "Reset Items"), 1);
    turn(&view, cx, pages::PLUGINS, Some(RUST));
    let release = pause(&view, cx);
    press(cx, Role::Switch, "Sound");
    assert_eq!(count(cx, "Reset Note") + count(cx, "Reset Items"), 0);
    overview(&view, cx, 1);
    assert_eq!(count(cx, "Reset Sound"), 1);
    assert_eq!(count(cx, "Reset Note") + count(cx, "Reset Items"), 0);
    press(cx, Role::Button, "Reset Sound");
    overview(&view, cx, 2);
    assert_eq!(count(cx, "Reset Note") + count(cx, "Reset Items"), 2);
    release.send(()).unwrap();
    settle(&view, cx).await;
    example.saved(RUST, None, Some("B")).await;
    let saved = example.kernel.settings_snapshot(RUST).await.unwrap();
    assert!(saved.is_set("empty") && saved.is_set("note") && !saved.is_set("pass"));
    cx.update(|window, _| window.remove_window());
    example.kernel.close().await;
}
