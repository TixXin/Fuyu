use super::*;

#[gpui::test]
fn an_unreadable_receipt_cannot_reassign_a_drop_during_recovery(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replaced in [false, true] {
            let host = ready(kind, cx);
            host.fail_reads(0, 2);
            cx.update(|cx| {
                host.patch(1, 0, "Oslo", cx);
                land(&host, cx, "2", taller);
                changed(&host, cx);
            });
            cx.run_until_parked();
            let mut stored = initial();
            city(&mut stored, 0, 1, "Oslo");
            host.stored(&[(Card(1, 1), Ok(Written))], 1, &stored);
            assert_eq!(host.confirmed(), initial());
            let mut preview = initial();
            taller(&mut preview);
            assert_eq!(cx.read(|cx| host.visible(cx)), preview);
            if replaced {
                host.install("new");
            }
            cx.update(|cx| host.bridge.set_desktop(stored.clone(), cx));
            if replaced {
                host.check(cx, &[], 0, &stored);
                cx.update(|cx| {
                    land(&host, cx, "2", taller);
                    changed(&host, cx);
                });
            }
            taller(&mut stored);
            host.check(cx, &[(Layout, Ok(Written))], 1, &stored);
            host.close();
        }
    }
}

#[gpui::test]
fn failed_writes_and_reads_do_not_retry_the_submitted_position(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = ready(kind, cx);
        host.fail_layout();
        host.fail_read();
        cx.update(|cx| {
            land(&host, cx, "1", across);
            changed(&host, cx);
        });
        host.check(cx, &[(Layout, Err("disk full".into()))], 0, &initial());
        cx.update(|cx| {
            host.install("new");
            land(&host, cx, "2", taller);
            changed(&host, cx);
        });
        let mut expected = initial();
        taller(&mut expected);
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn retiring_the_desktop_kernel_or_number_invalidates_the_sent_gesture(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replacement in 0..3 {
            let host = ready(kind, cx);
            cx.update(|cx| {
                land(&host, cx, "1", across);
                changed(&host, cx);
                match replacement {
                    0 => host.attach(initial(), cx),
                    1 => {
                        let kernel = host.bridge.kernel().unwrap();
                        host.bridge.kernel.replace(Some(Arc::new(kernel.downgrade().upgrade().unwrap())));
                    }
                    _ => {
                        let mut missing = initial();
                        missing.cards.remove("1").unwrap();
                        host.external_edit(&initial(), &missing);
                        host.bridge.set_desktop(missing, cx);
                        host.external(&initial());
                        host.bridge.set_desktop(initial(), cx);
                    }
                }
            });
            host.check(cx, &[], 0, &initial());
            host.close();
        }
    }
}

#[gpui::test]
fn missing_and_withdrawn_widgets_keep_only_their_own_placeholder_move(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for missing in [false, true] {
            let host = ready(kind, cx);
            if missing {
                host.uninstall();
            } else {
                host.install_widget("other", "timer");
            }
            cx.update(|cx| {
                land_as(&host, cx, "2", None, taller);
                changed(&host, cx);
            });
            let mut expected = initial();
            taller(&mut expected);
            host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
            cx.update(|cx| {
                land_as(&host, cx, "1", None, across);
                changed(&host, cx);
                host.install("restored");
            });
            host.check(cx, &[], 0, &expected);
            host.close();
        }
    }
}

#[gpui::test]
fn cancelled_puts_and_a_round_trip_do_not_mark_unrelated_layouts(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = ready(kind, cx);
        cx.update(|cx| {
            let desktop = host.bridge.desktop().unwrap();
            let guard = drag::guard(
                &Rc::downgrade(&host.bridge), desktop.entity_id(), PLUGIN, "clock", Some(Standing::Ready),
            ).unwrap();
            let mut target = initial();
            taller(&mut target);
            guard("2", (Home::default(), initial().cards.items[1].frame),
                (Home::default(), target.cards.items[1].frame), &mut || false);
            land(&host, cx, "1", across);
            land(&host, cx, "1", |s| s.cards.items[0] = initial().cards.items[0].clone());
            changed(&host, cx);
            host.install("new");
            host.layout(cx, taller);
        });
        let mut expected = initial();
        taller(&mut expected);
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_later_read_cannot_supply_a_number_missing_or_ambiguous_at_receipt(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for duplicate in [false, true] {
            let host = ready(kind, cx);
            cx.update(|cx| {
                land(&host, cx, "1", across);
                let mut raw = initial();
                if duplicate {
                    raw.cards.items.push(raw.cards.items[0].clone());
                } else {
                    raw.cards.remove("1").unwrap();
                }
                host.external(&raw);
                changed(&host, cx);
                host.external(&initial());
            });
            host.check(cx, &[], 0, &initial());
            host.close();
        }
    }
}
