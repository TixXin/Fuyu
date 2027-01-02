use app_kernel::{PluginRecord, PluginState, Status};
use gpui::{AsyncWindowContext, Context, EntityId, WeakEntity, Window};

use super::{Entry, Error, FreshSettings, Owner, Source, State, Target, Word, fields, options, pages};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Access {
    #[default]
    Ready,
    Choices(Word),
    Locked(Word),
}

impl Access {
    pub(super) fn problem(self) -> Option<Word> {
        match self {
            Self::Ready => None,
            Self::Choices(why) | Self::Locked(why) => Some(why),
        }
    }
}

pub(super) struct Refresh {
    window: AsyncWindowContext,
    view: WeakEntity<FreshSettings>,
}

impl Refresh {
    pub(super) fn new(window: &Window, cx: &Context<FreshSettings>) -> Self {
        Self { window: window.to_async(cx), view: cx.weak_entity() }
    }

    pub(super) fn changed(&self, form: EntityId, read: u64, before: Access) {
        let view = self.view.clone();
        self.window.spawn(async move |cx| {
            let _ = view.update_in(cx, |this, window, cx| {
                if this.form.entity_id() == form && this.plugin_edit.read == read
                    && this.reading.get() == read && this.plugin_edit.access == before {
                    this.fill(window, cx);
                    cx.notify();
                }
            });
        }).detach();
    }
}

impl Owner {
    fn verify(&self, source: &dyn Source, entry: &Entry) -> Result<PluginState, Word> {
        let mut states = source.plugin_states().ok_or(Word::PluginSourceUnknown)?;
        let state = match states.remove(&entry.plugin) {
            Some(PluginRecord::Installed(state)) => state,
            Some(PluginRecord::Unknown) => return Err(Word::PluginSourceUnknown),
            None => return Err(Word::PluginEditMissing),
        };
        if state.update_pending || matches!(state.status, Some(Status::Updating)) {
            return Err(Word::PluginEditBusy);
        }
        let original = entry.values.read_owner.upgrade().ok_or(Word::PluginSourceUnknown)?;
        match state.matches_manifest(&original) {
            Some(false) if !self.confirmed.matches_state(&state) => Err(Word::PluginSourceChanged),
            Some(true) if self.confirmed.matches_state(&state) => Ok(state),
            _ => Err(Word::PluginSourceUnknown),
        }
    }
}

impl Target {
    pub(super) fn installed(&self, view: &FreshSettings) -> bool {
        match view.original_installation(self.plugin()) {
            Ok(Some(state)) => self.snapshot.matches_state(&state),
            Ok(None) => self.snapshot.is_demo(),
            Err(why) => {
                view.refresh_if_blocked(Access::Locked(why));
                false
            }
        }
    }
}

impl FreshSettings {
    pub(super) fn refresh_if_blocked(&self, access: Access) {
        let state = &self.plugin_edit;
        if !matches!(access, Access::Ready | Access::Choices(Word::ReadingSetting))
            && access != state.access && !matches!(state.access, Access::Locked(_))
            && let Some(refresh) = &state.refresh_access {
            refresh.changed(self.form.entity_id(), state.read, state.access);
        }
    }

    fn original_installation(&self, plugin: &str) -> Result<Option<PluginState>, Word> {
        let state = &self.plugin_edit;
        let unknown = Word::PluginSourceUnknown;
        let owner = self.known.plugins.get(plugin).ok_or(unknown)?.as_ref().map_err(|e| fields::message(*e))?;
        if let Some(why) = owner.unverified.get() { return Err(*why); }
        if let Some(error) = owner.stopped.get() { return Err(fields::message(*error)); }
        if state.page.as_ref() != Some(&self.at) || pages::plugin_of(&self.at) != Some(plugin)
            || !state.origin.as_ref().is_some_and(|origin| origin.same_owner(&owner.confirmed)) {
            return Err(unknown);
        }
        if owner.confirmed.is_demo() { return Ok(None); }
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin).ok_or(unknown)?;
        owner.verify(self.source.as_ref(), entry).map(Some).inspect_err(|why| {
            let _ = owner.unverified.set(*why);
        })
    }

    pub(super) fn valid_deferred_target(&self, target: &Target, allow_unread: bool) -> bool {
        if !self.loaded || target.read == 0 || target.read != self.plugin_edit.read
            || (!allow_unread && !self.plugin_edit.has_read(self.reading.get()))
            || options::dynamic(&target.field) || super::is_table(&target.field)
        {
            return false;
        }
        let Some((plugin, name)) = super::spec::parts(&target.row.key) else { return false };
        if plugin != target.plugin() || name != target.field.key || name.is_empty()
            || name.contains(|c: char| c.is_control() || c.is_whitespace())
            || pages::plugin_of(&target.page) != Some(plugin)
            || self.plugin_edit.failed.contains_key(plugin)
        {
            return false;
        }
        let Some(Ok(owner)) = self.known.plugins.get(plugin) else { return false };
        if owner.unverified.get().is_some() || owner.stopped.get().is_some()
            || owner.confirmed.plugin() != plugin
            || !owner.session.same_session(&target.session)
            || !owner.confirmed.same_owner(&target.snapshot)
        {
            return false;
        }
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed) else {
            return false;
        };
        let mut fields = entry.settings.iter().filter(|field| field.key == name);
        let Some(field) = fields.next().filter(|_| fields.next().is_none()) else { return false };
        if field != &target.field || !super::ordinary(field) || !entry.editable(field)
            || owner.confirmed.values().get(name) != Some(entry.now(field))
        {
            return false;
        }
        owner.confirmed.is_demo()
            || owner.verify(self.source.as_ref(), entry).is_ok_and(|state| target.snapshot.matches_state(&state))
    }

    pub(super) fn plugin_access(&self, plugin: &str) -> Access {
        if let Some(failure) = self.plugin_edit.failed.get(plugin) {
            return Access::Locked(failure.reason);
        }
        let owner = self.known.plugins.get(plugin);
        if let Some(Err(error)) = owner {
            return Access::Locked(match error {
                Error::NotInstalled => Word::PluginEditMissing,
                Error::Conflict => Word::PluginSourceUnknown,
                _ => fields::message(*error),
            });
        }
        if !self.loaded || self.reading.get() != self.plugin_edit.read {
            if let Some(Ok(owner)) = owner && let Some(why) = owner.unverified.get() {
                return Access::Locked(*why);
            }
            return match self.plugin_edit.access {
                locked @ Access::Locked(_) => locked,
                _ => Access::Choices(Word::ReadingSetting),
            };
        }
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else {
            return if owner.is_none() && plugin != crate::deputy::KEY && self.known.facts.card(plugin).is_none() {
                Access::Locked(Word::PluginEditMissing)
            } else {
                Access::Ready
            };
        };
        match self.original_installation(plugin) {
            Err(why) => Access::Locked(why),
            Ok(_) if !entry.values.running || !entry.settings.iter().any(options::dynamic) => Access::Ready,
            Ok(None) => Access::Choices(Word::PluginChoicesDemo),
            Ok(Some(state)) => self.choice_access(plugin, &state),
        }
    }
}

impl State {
    pub(super) fn keep_blocked(&mut self, plugin: &str, why: Word) {
        let typed = self.typing.extract_if(.., |_, input| input.target.plugin() == plugin).collect::<Vec<_>>();
        for (key, input) in typed {
            self.pending.remove(&key);
            self.retain_draft(input, why);
        }
        self.submitted.retain(|key| self.typing.contains_key(key));
        let cells: Vec<_> = self.cells.iter().filter(|(_, cell)| cell.target.plugin() == plugin)
            .map(|(key, _)| key.clone()).collect();
        for key in cells {
            self.fold_cell(&key);
        }
        self.stop_tables(plugin, why);
        self.released.retain(|_, target| target.plugin() != plugin);
    }
}
