use super::*;

fn at(runtime: PluginRuntime, id: &str, generation: u32) -> Surface {
    Surface::new(Point::Line, id)
        .with_instance((runtime == Node).then(|| format!("copy#{generation}")))
}

fn put(runtime: PluginRuntime, id: &str, generation: u32) -> Outbound {
    let text = format!("{id} {generation}");
    let line = Line::new().with_spans(vec![Span::new(text)]).with_ttl_ms(8000);
    Outbound::Put { surface: at(runtime, id, generation), content: raw(&line).unwrap() }
}

fn pair(runtime: PluginRuntime, received: &Received) -> Act {
    let received = received.clone();
    let mut generations = [0, 0];
    plain(&[], move |message, out| {
        match message {
            Inbound::Start(_) => {
                out.said.push(put(runtime, "progress", 0));
                out.said.push(put(runtime, "count", 0));
            }
            Inbound::Command { id, input, .. } => {
                if input.is_some() {
                    out.said.push(put(runtime, "progress", 1));
                }
                out.done(*id, serde_json::Value::Null);
            }
            Inbound::Closed { surface, why: Closed::Expired } => {
                lock(&received).push(("pair", surface.clone()));
                let generation = &mut generations[usize::from(surface.id == "count")];
                *generation += 1;
                out.said.push(put(runtime, &surface.id, *generation));
            }
            _ => {}
        }
        Ok(())
    })
}

fn rows(k: &Kernel, runtime: PluginRuntime, expected: &[(&str, u32)]) -> Vec<u64> {
    let placed = k.placed(Point::Line);
    assert_eq!(placed.len(), expected.len());
    expected.iter().map(|&(id, generation)| {
        let Outbound::Put { surface, content } = put(runtime, id, generation) else { unreachable!() };
        let row = placed.iter().find(|row| &*row.plugin == ID && row.surface == surface).unwrap();
        assert_eq!(row.content.get(), content.get());
        row.revision
    }).collect()
}

#[tokio::test(start_paused = true)]
async fn the_publishing_copy_can_refill_both_slots_as_soon_as_it_hears_each_close() {
    for runtime in [Rust, Node] {
        let world = World::new();
        world.fakes.node.store(true, Ordering::SeqCst);
        let received = Received::default();
        let log = received.clone();
        world.fakes.script("pair", move || pair(runtime, &log));
        install(&world, "pair", runtime).await;
        let k = &world.kernel;
        let a = |n| at(runtime, "progress", n);
        let b = |n| at(runtime, "count", n);
        let initial = [("progress", 0), ("count", 0)];
        let original = rows(k, runtime, &initial);
        assert_eq!(placements(&world), [a(0), b(0)]);
        lock(&world.news).clear();
        if runtime == Node {
            k.command(ID, "sync", Some(true.into())).await.unwrap();
            assert_eq!(rows(k, runtime, &initial), original);
            assert!(placements(&world).is_empty());
        }

        assert!(k.close_line(ID, a(0), original[0], Closed::Expired));
        assert!(!k.close_line(ID, a(0), original[0], Closed::Expired));
        assert_eq!(rows(k, runtime, &[("count", 0)]), [original[1]]);
        assert_eq!(placements(&world), [a(0)]);
        assert!(lock(&received).is_empty());
        sync(k).await;
        let next = rows(k, runtime, &[("progress", 1), ("count", 0)]);
        assert!(next[0] > original[0]);
        assert_eq!(next[1], original[1]);
        assert_eq!(placements(&world), [a(0), a(1)]);
        assert_eq!(*lock(&received), [("pair", a(0))]);

        lock(&world.news).clear();
        assert!(!k.close_line(ID, a(0), original[0], Closed::Expired));
        assert!(k.close_line(ID, b(0), next[1], Closed::Expired));
        assert!(k.close_line(ID, a(1), next[0], Closed::Expired));
        assert!(k.placed(Point::Line).is_empty());
        assert_eq!(placements(&world), [b(0), a(1)]);
        assert_eq!(lock(&received).len(), 1);
        sync(k).await;
        let rotated = rows(k, runtime, &[("progress", 2), ("count", 1)]);
        assert!(rotated[0] > next[0] && rotated[1] > next[1]);
        assert_eq!(placements(&world), [b(0), a(1), b(1), a(2)]);
        assert_eq!(*lock(&received), [("pair", a(0)), ("pair", b(0)), ("pair", a(1))]);
        assert_eq!(world.heard(ID, "\"closed\""), 3);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_trial_does_not_restore_an_expired_row_or_forward_its_close() {
    for (from, to) in [(Rust, Node), (Node, Rust)] {
        let (world, received) = first(from).await;
        let k = &world.kernel;
        let original = line(k);
        let weak = Arc::downgrade(k);
        let log = received.clone();
        world.fakes.script("a", move || script("resumed", &log, false));
        world.fakes.script("broken", move || {
            let weak = weak.clone();
            plain(&[], move |message, out| {
                match message {
                    Inbound::Start(_) => out.said.push(post()),
                    Inbound::Render { .. } => {
                        let k = weak.upgrade().unwrap();
                        assert_eq!(line(&k).revision, original.revision);
                        assert!(!expire(&k, original.revision));
                        assert!(k.placed(Point::Line).is_empty());
                        return fake::crash();
                    }
                    _ => {}
                }
                Ok(())
            })
        });
        lock(&world.news).clear();
        let folder = package(&world, "broken", to);
        assert!(k.install(folder, false, Patience::User).await.is_err());
        world.up(ID).await;
        sync(k).await;
        assert_eq!(world.heard(ID, "{\"render\":"), 1);
        assert_eq!(placements(&world), [surface()]);
        assert!(k.placed(Point::Line).is_empty());
        assert!(lock(&received).is_empty());
        assert_eq!(world.heard(ID, "\"closed\""), 0);
        k.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn expiry_during_disable_cannot_wake_either_copy_or_refresh_the_removal_twice() {
    for runtime in [Rust, Node] {
        let (world, received) = first(runtime).await;
        let k = &world.kernel;
        let revision = line(k).revision;
        let weak = Arc::downgrade(k);
        let launches = world.fakes.launches.load(Ordering::SeqCst);
        let observed = Arc::new(OnceLock::new());
        let record = observed.clone();
        lock(&world.news).clear();
        *lock(&world.fakes.stopping) = Some(Box::pin(async move {
            let k = weak.upgrade().unwrap();
            assert_eq!(line(&k).revision, revision);
            record.set((expire(&k, revision), k.placed(Point::Line).len())).unwrap();
        }));
        k.turn_off(ID, app_kernel::Why::User).await.unwrap();
        assert_eq!(observed.get(), Some(&(false, 0)));
        assert!(matches!(k.status(ID), Some(Status::Off { .. })));
        assert!(!expire(k, revision));
        assert_eq!(world.fakes.launches.load(Ordering::SeqCst), launches);
        assert_eq!(placements(&world), [surface()]);
        k.turn_on(ID).await.unwrap();
        world.up(ID).await;
        sync(k).await;
        let fresh = line(k).revision;
        assert!(fresh > revision && !expire(k, revision));
        assert_eq!(placements(&world), [surface(), surface()]);
        assert!(lock(&received).is_empty());
        assert_eq!(world.heard(ID, "\"closed\""), 0);
        k.close().await;
    }
}
