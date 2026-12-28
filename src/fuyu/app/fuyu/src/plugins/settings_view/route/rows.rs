use super::*;

struct Load {
    block: Weak<Block>,
    request: Request,
    range: Range,
    key: (String, u32),
}

impl Block {
    pub(super) fn cancel_rows(&self, list: &str, from: Option<u32>) {
        self.rows.borrow_mut().retain(|(key, start), _| {
            from.is_some_and(|at| at != *start) || key.split_once(':').is_none_or(|(_, name)| name != list)
        });
    }
}

impl Load {
    fn current(&self, bridge: &Bridge, block: &Rc<Block>) -> Option<(Rc<ViewSlot>, u64)> {
        let range = &self.range;
        let version = bridge.refresh.borrow().version(&block.local, &range.list);
        if block.request.get() != self.request || block.page.entity_id() != range.source
            || version != range.version || !Rc::ptr_eq(&bridge.settings_views.local(&block.local)?, block)
        {
            return None;
        }
        let slot = block.current()?;
        Arc::ptr_eq(bridge.settings_views.host()?.kernel(), slot.kernel()).then_some((slot, version))
    }

    fn ready(&self, bridge: &Bridge) -> bool {
        let Some(block) = self.block.upgrade() else { return false };
        if !block.rows.borrow().contains_key(&self.key) { return false; }
        if self.current(bridge, &block).is_none() {
            block.rows.borrow_mut().remove(&self.key);
            return false;
        }
        true
    }

    fn finish(self, bridge: &Bridge, rows: Option<Rows>, window: &mut Window, cx: &mut App) {
        let Some(block) = self.block.upgrade() else { return };
        if block.rows.borrow_mut().remove(&self.key).is_none() { return; }
        let Some((slot, version)) = self.current(bridge, &block) else { return };
        if slot.window.window_id() != window.window_handle().window_id() { return; }
        let range = self.range;
        let ok = rows.filter(|rows| range.accepts(block.page.entity_id(), version, rows))
            .is_some_and(|mut rows| {
                prepare_rows(&mut rows.rows, block.draft.borrow().as_ref());
                block.page.update(cx, |page, cx| page.put_rows(&range.list, rows.from, rows.rows, window, cx))
            });
        if ok {
            bridge.bind(&block.local, &block.page, cx);
        } else {
            block.page.update(cx, |page, cx| page.rows_failed(&range.list, range.from, cx));
        }
    }
}

impl Bridge {
    pub(super) fn settings_rows(&self, block: &Rc<Block>, slot: &ViewSlot, range: Range, cx: &mut App) {
        let Some(owner) = slot.render_owner() else { return };
        let page = block.page.read(cx);
        if page.list(&range.list).is_none() && page.grid(&range.list).is_none() { return; }
        let read = slot.kernel().rows_for(
            &slot.plugin, &owner, slot.surface.clone(), range.list.clone(), range.from, range.to,
        );
        block.cancel_rows(&range.list, Some(range.from));
        let serial = self.settings_views.serial.get() + 1;
        self.settings_views.serial.set(serial);
        let key = (format!("{serial}:{}", range.list), range.from);
        let load = Load { block: Rc::downgrade(block), request: slot.request(), range, key: key.clone() };
        let (bridge, window) = (self.me.clone(), slot.window);
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |cx| {
            if bridge.upgrade().is_none_or(|bridge| !load.ready(&bridge)) { return; }
            let rows = executor.spawn(async move {
                let bytes = read.await.ok()?;
                decode::<Rows>(&bytes).ok()
            }).await;
            let Some(bridge) = bridge.upgrade() else { return };
            let _ = window.update(cx, |_, window, cx| load.finish(&bridge, rows, window, cx));
        });
        block.rows.borrow_mut().insert(key, task);
    }
}
